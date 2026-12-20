#!/usr/bin/env bash
# Put the push relay on a server, or update it there. See docs/relay.md.
#
#   First time:  deploy.sh root@SERVER push.example.com AuthKey_ABCDE12345.p8
#   Update:      deploy.sh root@SERVER
#
# SERVER is an Ubuntu or Debian machine you can ssh to as root; nothing has to
# be installed on it. The image is built here, with Docker, and sent over ssh,
# so there is no registry, and the server needs no memory to compile.
#
# The key goes over ssh into a file only root can read. The relay's own secret
# is made on the first run and kept on later ones: a new one would stop every
# pass until each phone has opened the app again.
set -euo pipefail

die() { echo "deploy: $*" >&2; exit 1; }

[ $# -eq 1 ] || [ $# -eq 3 ] || die "usage: deploy.sh root@SERVER [DOMAIN KEY.p8]"
server=$1
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
dir=/opt/jatayu-relay

# Optional, passed on to the relay when set. Credentials may be given as the
# key's JSON text or as a local file, whose text is sent instead of its path.
fcm_project=${JATAYU_RELAY_FCM_PROJECT:-}
fcm_credentials=${JATAYU_RELAY_FCM_CREDENTIALS:-}
if [ -n "$fcm_credentials" ] && [ -f "$fcm_credentials" ]; then
  fcm_credentials=$(tr -d '\r\n' <"$fcm_credentials")
fi
if [ -n "$fcm_credentials" ]; then
  fcm_credentials=$(printf '%s' "$fcm_credentials" | tr -d '\r\n')
fi

# Everything goes wrong here, before the server is touched, if it can.
docker info >/dev/null 2>&1 || die "Docker is not running on this computer"
if [ $# -eq 3 ]; then
  domain=$2 keyfile=$3
  [[ $domain =~ ^[A-Za-z0-9.-]+\.[A-Za-z]+$ ]] || die "$domain is not a domain name"
  [ -f "$keyfile" ] || die "there is no file $keyfile"
  grep -q 'BEGIN PRIVATE KEY' "$keyfile" || die "$keyfile is not a .p8 key from Apple"
  key=$(grep -v -- '-----' "$keyfile" | tr -d ' \r\n')
  key_id=${JATAYU_RELAY_APNS_KEY_ID:-$(basename "$keyfile" | sed -nE 's/^AuthKey_([A-Za-z0-9]{10})\.p8$/\1/p')}
  [ -n "$key_id" ] || die "the key id is not in the file's name: set JATAYU_RELAY_APNS_KEY_ID"
  # The app the relay pushes to is the one this repository builds.
  conf=$root/crates/jatayu-app/tauri.conf.json
  team=$(sed -nE 's/.*"developmentTeam": *"([^"]+)".*/\1/p' "$conf" | head -1)
  topic=$(sed -nE 's/.*"identifier": *"([^"]+)".*/\1/p' "$conf" | head -1)
  [ -n "$team" ] && [ -n "$topic" ] || die "no team or app id in $conf"
fi

arch=$(ssh "$server" uname -m) || die "could not ssh to $server"
case $arch in
  x86_64) platform=linux/amd64 ;;
  aarch64) platform=linux/arm64 ;;
  *) die "the server is $arch, which this does not build for" ;;
esac

if [ $# -eq 1 ]; then
  domain=$(ssh "$server" "sed -n 's/^JATAYU_RELAY_DOMAIN=//p' $dir/.env 2>/dev/null" || true)
  [ -n "$domain" ] || die "nothing is set up on $server yet: give the domain and the key too"
fi

echo "==> Building the relay for $platform"
docker build --platform "$platform" -f "$here/Dockerfile" -t jatayu-relay:current "$root"

echo "==> Getting $server ready"
ssh "$server" "set -eu
  if ! docker compose version >/dev/null 2>&1; then
    export DEBIAN_FRONTEND=noninteractive
    command -v curl >/dev/null || { apt-get update -q; apt-get install -y -q curl; }
    curl -fsSL https://get.docker.com -o /tmp/get-docker.sh
    sh /tmp/get-docker.sh
  fi
  mkdir -p $dir && chmod 700 $dir"

if [ $# -eq 3 ]; then
  # Read from standard input, so that no secret is ever in a command line.
  ssh "$server" "set -eu; umask 077; cd $dir
    secret=\$(sed -n 's/^JATAYU_RELAY_SECRET=//p' .env 2>/dev/null || true)
    [ -n \"\$secret\" ] || secret=\$(od -An -N32 -tx1 /dev/urandom | tr -d ' \n')
    { cat; echo \"JATAYU_RELAY_SECRET=\$secret\"; } > .env.new
    mv .env.new .env" <<ENV
JATAYU_RELAY_DOMAIN=$domain
JATAYU_RELAY_APNS_KEY=$key
JATAYU_RELAY_APNS_KEY_ID=$key_id
JATAYU_RELAY_APNS_TEAM_ID=$team
JATAYU_RELAY_APNS_TOPIC=$topic
JATAYU_RELAY_FCM_PROJECT=$fcm_project
JATAYU_RELAY_FCM_CREDENTIALS='$fcm_credentials'
ENV
fi

echo "==> Sending it"
docker save jatayu-relay:current | gzip | ssh "$server" "gunzip | docker load"
# COPYFILE_DISABLE: no `._` files from a Mac.
COPYFILE_DISABLE=1 tar -C "$here" -cf - compose.yaml Caddyfile | ssh "$server" "tar -C $dir --no-same-owner -xf -"

echo "==> Starting it"
# --force-recreate: Caddy does not notice a new Caddyfile by itself.
ssh "$server" "cd $dir && docker compose up -d --force-recreate --remove-orphans && docker image prune -f >/dev/null"

echo "==> Waiting for https://$domain/health"
for _ in $(seq 1 40); do
  # Not -f: an unhealthy relay's answer says what is wrong.
  said=$(curl -sS --max-time 5 "https://$domain/health" 2>/dev/null || true)
  case $said in
    *'"ok":true'*)
      echo "The relay is up at https://$domain, and the push services accept its keys."
      exit 0 ;;
    *'"refused"'*)
      echo "The relay is up, but a push service refuses its key: $said" >&2
      ssh "$server" "cd $dir && docker compose logs --tail 5 relay" >&2
      exit 1 ;;
  esac
  sleep 3
done
echo "It was started, but https://$domain/health does not answer as it should." >&2
echo "Does $domain point at the server, and are ports 80 and 443 open? Its logs:" >&2
ssh "$server" "cd $dir && docker compose logs --tail 20" >&2
exit 1
