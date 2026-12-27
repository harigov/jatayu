#!/usr/bin/env bash
# Put the push relay on Google Cloud Run, or update it there. See docs/relay.md.
#
#   First time:  cloud-run.sh PROJECT AuthKey_ABCDE12345.p8
#   Update:      cloud-run.sh PROJECT
#
# PROJECT is a Google Cloud project with billing on, and `gcloud` signed in as
# somebody who owns it. REGION is us-central1 unless set. Nothing is built
# here: Cloud Build builds the image from only what cargo needs (the same files
# Dockerfile.dockerignore lets through), so this needs no Docker.
#
# Apple's key and the relay's own secret go into Secret Manager, readable only
# by the service's own account. Set JATAYU_RELAY_FCM_PROJECT to also send to
# Android; on Cloud Run it needs no key, since the service account gets its
# token from the metadata server (see infra/firebase). The secret is made on the first run and kept
# on later ones: a new one would stop every pass until each phone has opened
# the app again. One copy at most, since the limits are counted in memory;
# none while nobody pushes, since passes are sealed, not stored.
#
# Cloud Run writes a log line with the caller's address for every request. An
# exclusion on the project's _Default sink keeps this service's lines out of
# the stored logs.
set -euo pipefail

die() { echo "cloud-run: $*" >&2; exit 1; }

[ $# -eq 1 ] || [ $# -eq 2 ] || die "usage: cloud-run.sh PROJECT [KEY.p8]"
project=$1
region=${REGION:-us-central1}
service=jatayu-relay
fcm_project=${JATAYU_RELAY_FCM_PROJECT:-}
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
account=$service@$project.iam.gserviceaccount.com
image=$region-docker.pkg.dev/$project/$service/relay:$(git -C "$root" rev-parse --short HEAD)
g() { gcloud --project "$project" --quiet "$@"; }

command -v gcloud >/dev/null || die "gcloud is not installed"
g projects describe "$project" >/dev/null || die "cannot reach project $project: gcloud auth login?"

if [ $# -eq 2 ]; then
  keyfile=$2
  [ -f "$keyfile" ] || die "there is no file $keyfile"
  grep -q 'BEGIN PRIVATE KEY' "$keyfile" || die "$keyfile is not a .p8 key from Apple"
  key_id=${JATAYU_RELAY_APNS_KEY_ID:-$(basename "$keyfile" | sed -nE 's/^AuthKey_([A-Za-z0-9]{10})\.p8$/\1/p')}
  [ -n "$key_id" ] || die "the key id is not in the file's name: set JATAYU_RELAY_APNS_KEY_ID"
  # The app the relay pushes to is the one this repository builds.
  conf=$root/crates/jatayu-app/tauri.conf.json
  team=$(sed -nE 's/.*"developmentTeam": *"([^"]+)".*/\1/p' "$conf" | head -1)
  topic=$(sed -nE 's/.*"identifier": *"([^"]+)".*/\1/p' "$conf" | head -1)
  [ -n "$team" ] && [ -n "$topic" ] || die "no team or app id in $conf"
elif ! g run services describe "$service" --region "$region" >/dev/null 2>&1; then
  die "nothing is set up in $project ($region) yet: give the key too"
fi

echo "==> Getting $project ready"
g services enable run.googleapis.com cloudbuild.googleapis.com \
  artifactregistry.googleapis.com secretmanager.googleapis.com logging.googleapis.com
g artifacts repositories describe "$service" --location "$region" >/dev/null 2>&1 ||
  g artifacts repositories create "$service" --location "$region" --repository-format docker
g iam service-accounts describe "$account" >/dev/null 2>&1 ||
  g iam service-accounts create "$service" --display-name "Jatayu push relay"

secret() { # name, value on stdin: a new version, the secret made if missing
  g secrets describe "$1" >/dev/null 2>&1 ||
    g secrets create "$1" --replication-policy automatic >/dev/null
  g secrets versions add "$1" --data-file=- >/dev/null
  g secrets add-iam-policy-binding "$1" --member "serviceAccount:$account" \
    --role roles/secretmanager.secretAccessor >/dev/null
}
if [ $# -eq 2 ]; then
  secret jatayu-relay-apns-key <"$keyfile"
  # Made only when there is provably none: a failure to look (a lapsed
  # sign-in, a missing permission) must stop here, not replace the secret.
  enabled=""
  if g secrets describe jatayu-relay-secret >/dev/null 2>&1; then
    enabled=$(g secrets versions list jatayu-relay-secret --filter state=enabled \
      --limit 1 --format 'value(name)') || die "could not read jatayu-relay-secret's versions"
  fi
  if [ -z "$enabled" ]; then
    openssl rand -hex 32 | tr -d '\n' | secret jatayu-relay-secret
  fi
fi

echo "==> Building the relay with Cloud Build"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
(cd "$root" && git ls-files -z --cached --others --exclude-standard -- \
  Cargo.toml Cargo.lock vendor \
  ':(glob)crates/*/Cargo.toml' ':(glob)crates/*/build.rs' \
  ':(glob)crates/*/src/**/*.rs' ':(glob)crates/*/tests/**/*.rs' \
  ':(glob)crates/*/examples/**/*.rs' ':(glob)crates/*/benches/**/*.rs' |
  while IFS= read -r -d '' f; do [ -e "$f" ] && printf '%s\0' "$f"; done |
  tar --null -T - -cf - | tar -xf - -C "$stage")
cp "$here/Dockerfile" "$stage/Dockerfile"
g builds submit "$stage" --region "$region" --tag "$image" --machine-type e2-highcpu-8

# Added before the service takes requests, and only once: a second exclusion of
# the same name is an error.
exclusion=$service-request-logs
sink=$(g logging sinks describe _Default --format=json)
case $sink in
  *"\"$exclusion\""*) ;;
  *)
    requests="projects/$project/logs/run.googleapis.com%2Frequests"
    filter="resource.type=\"cloud_run_revision\" AND resource.labels.service_name=\"$service\""
    filter="$filter AND logName=\"$requests\""
    g logging sinks update _Default --add-exclusion="name=$exclusion,filter=$filter" >/dev/null
    ;;
esac

echo "==> Deploying $service"
deploy=(run deploy "$service" --image "$image" --region "$region"
  --service-account "$account" --allow-unauthenticated
  --min-instances 0 --max-instances 1 --cpu 1 --memory 256Mi --port 8080)
if [ $# -eq 2 ]; then
  fcm_env=""
  [ -z "$fcm_project" ] || fcm_env=",JATAYU_RELAY_FCM_PROJECT=$fcm_project"
  deploy+=(--set-env-vars "JATAYU_RELAY_BEHIND_PROXY=1,JATAYU_RELAY_APNS_KEY_ID=$key_id,JATAYU_RELAY_APNS_TEAM_ID=$team,JATAYU_RELAY_APNS_TOPIC=$topic$fcm_env"
    --set-secrets "JATAYU_RELAY_SECRET=jatayu-relay-secret:latest,JATAYU_RELAY_APNS_KEY=jatayu-relay-apns-key:latest")
elif [ -n "$fcm_project" ]; then
  deploy+=(--update-env-vars "JATAYU_RELAY_FCM_PROJECT=$fcm_project")
fi
g "${deploy[@]}"

url=$(g run services describe "$service" --region "$region" --format 'value(status.url)')
echo "==> Waiting for the push services to accept the keys"
for _ in $(seq 30); do
  health=$(curl -fsS "$url/health" 2>/dev/null || true)
  case $health in
    *'"ok":true'*) echo "The relay is at $url"; exit 0 ;;
    *refused*) die "a push service refused a key: $health" ;;
  esac
  sleep 4
done
die "the push services did not answer in time: $health"
