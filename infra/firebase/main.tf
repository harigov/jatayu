terraform {
  required_providers {
    google-beta = {
      source  = "hashicorp/google-beta"
      version = ">= 6.0"
    }
  }
}

provider "google-beta" {
  project               = var.project
  user_project_override = true
  billing_project       = var.project
}

data "google_project" "current" {
  provider   = google-beta
  project_id = var.project
}

locals {
  apis = toset([
    "firebase.googleapis.com",
    "fcm.googleapis.com",
    "fcmregistrations.googleapis.com",
    "firebaseinstallations.googleapis.com",
  ])
  # The account crates/jatayu-relay/deploy/cloud-run.sh runs the relay as.
  relay_service_account = var.relay_service_account != "" ? var.relay_service_account : "jatayu-relay@${var.project}.iam.gserviceaccount.com"
}

resource "google_project_service" "firebase" {
  for_each           = local.apis
  provider           = google-beta
  project            = var.project
  service            = each.value
  disable_on_destroy = false
}

resource "google_firebase_project" "default" {
  provider   = google-beta
  project    = var.project
  depends_on = [google_project_service.firebase]
}

resource "google_firebase_android_app" "default" {
  provider        = google-beta
  project         = google_firebase_project.default.project
  display_name    = "Jatayu"
  package_name    = var.android_package
  deletion_policy = "DELETE"
}

data "google_firebase_android_app_config" "default" {
  provider = google-beta
  project  = google_firebase_android_app.default.project
  app_id   = google_firebase_android_app.default.app_id
}

resource "google_project_iam_member" "relay_fcm" {
  provider   = google-beta
  project    = var.project
  role       = "roles/firebasecloudmessaging.admin"
  member     = "serviceAccount:${local.relay_service_account}"
  depends_on = [google_project_service.firebase]
}
