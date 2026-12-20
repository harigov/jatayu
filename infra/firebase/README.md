# Firebase for Android push

This makes the Firebase Android app and lets the push relay send through
Google's FCM. FCM is free; it needs no billing account of its own. The Google
Cloud project does need billing turned on for the APIs and IAM changes.

## Prerequisites

- `gcloud auth application-default login` with an account that can change the
  project.
- Firebase's terms may need to be accepted once in the console, when the
  project first gets Firebase added.

## Make it

```sh
cd infra/firebase
terraform init
terraform apply
```

The command leaves its state in this directory. It holds no keys: only the
app's ids and the API key that is public in every Android app. The project is
`jatayu-cloud` unless `-var=project=...` says otherwise. FCM rights go to
`jatayu-relay@PROJECT.iam.gserviceaccount.com`, the account
`crates/jatayu-relay/deploy/cloud-run.sh` runs the relay as; set
`-var=relay_service_account=...` if it runs as another. Run `cloud-run.sh`
once before this, so that account exists.

## Outputs

After `terraform apply`, export the four app outputs when building the Android
app (see `docs/mobile.md`):

```sh
export JATAYU_FIREBASE_APP_ID="$(terraform output -raw JATAYU_FIREBASE_APP_ID)"
export JATAYU_FIREBASE_API_KEY="$(terraform output -raw JATAYU_FIREBASE_API_KEY)"
export JATAYU_FIREBASE_PROJECT_ID="$(terraform output -raw JATAYU_FIREBASE_PROJECT_ID)"
export JATAYU_FIREBASE_SENDER_ID="$(terraform output -raw JATAYU_FIREBASE_SENDER_ID)"
```

Then redeploy the relay with the project id, so it turns the Google platform
on. On Cloud Run it needs no credentials: the relay's service account is
granted `roles/firebasecloudmessaging.admin` here and uses the metadata server.

```sh
fcm_project="$(terraform output -raw JATAYU_RELAY_FCM_PROJECT)"
cd ../..
JATAYU_RELAY_FCM_PROJECT="$fcm_project" crates/jatayu-relay/deploy/cloud-run.sh PROJECT
```
