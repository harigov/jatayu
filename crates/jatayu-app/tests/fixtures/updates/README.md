`latest.json` as a release carries it, and the public half of the throwaway key
that signed it. The private half was not kept. Read by the tests in
`src/updates/manifest.rs`, so that what the workflow's tools write and what the
app reads cannot drift apart.

`other.pub` is a second public key that signed nothing, for the tests of the
spare. It does not need remaking.

To remake both, from the top of the repository:

```sh
T=$(mktemp -d); F=crates/jatayu-app/tests/fixtures/updates; V=9.9.9-alpha.2
tauri="ui/node_modules/.bin/tauri"
mkdir "$T/dist"
for f in Jatayu_${V}_amd64.deb Jatayu-$V-1.x86_64.rpm Jatayu_${V}_amd64.AppImage \
  Jatayu_${V}_aarch64.app.tar.gz Jatayu_${V}_x64_en-US.msi Jatayu_${V}_x64-setup.exe; do
  echo "not really $f" > "$T/dist/$f"
done
CI=true $tauri signer generate --write-keys "$T/key" --password test
node scripts/update-manifest.mjs describe --dir "$T/dist" --version $V --tag v$V \
  --repo harigov/jatayu --out "$T/manifest"
TAURI_SIGNING_PRIVATE_KEY_PASSWORD=test $tauri signer sign --private-key-path "$T/key" "$T/manifest"
cp "$T/key.pub" "$F/test.pub"
node scripts/update-manifest.mjs seal --manifest "$T/manifest" --key "$F/test.pub" \
  --out "$F/latest.json"
rm -r "$T"
```
