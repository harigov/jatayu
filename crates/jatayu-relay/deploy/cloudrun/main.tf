locals {
  tauri = jsondecode(file("${path.module}/../../../../crates/jatayu-app/tauri.conf.json"))

  apns_team_id = local.tauri.bundle["iOS"]["developmentTeam"]
  apns_topic   = local.tauri.identifier

  github_repository = "harigov/jatayu"

  create_service = var.image != ""

  apis = toset([
    "artifactregistry.googleapis.com",
    "cloudresourcemanager.googleapis.com",
    "iam.googleapis.com",
    "iamcredentials.googleapis.com",
    "run.googleapis.com",
    "secretmanager.googleapis.com",
    "serviceusage.googleapis.com",
    "storage.googleapis.com",
    "sts.googleapis.com",
  ])

  deployer_roles = toset([
    "roles/artifactregistry.admin",
    "roles/browser",
    "roles/iam.serviceAccountAdmin",
    "roles/iam.workloadIdentityPoolAdmin",
    "roles/resourcemanager.projectIamAdmin",
    "roles/run.admin",
    "roles/secretmanager.admin",
    "roles/serviceusage.serviceUsageAdmin",
  ])
}

resource "google_project_service" "apis" {
  for_each = local.apis

  project            = var.project_id
  service            = each.value
  disable_on_destroy = false
}

resource "google_service_account" "relay" {
  project      = var.project_id
  account_id   = "${var.service_name}-runtime"
  display_name = "Jatayu push relay"

  depends_on = [google_project_service.apis]
}

resource "google_service_account" "deployer" {
  project      = var.project_id
  account_id   = "${var.service_name}-deployer"
  display_name = "Jatayu relay GitHub deployer"

  depends_on = [google_project_service.apis]
}

resource "google_iam_workload_identity_pool" "github" {
  project                   = var.project_id
  workload_identity_pool_id = "github"
  display_name              = "GitHub Actions"

  depends_on = [google_project_service.apis]
}

resource "google_iam_workload_identity_pool_provider" "github" {
  project                            = var.project_id
  workload_identity_pool_id          = google_iam_workload_identity_pool.github.workload_identity_pool_id
  workload_identity_pool_provider_id = "github"
  display_name                       = "GitHub Actions"
  attribute_mapping = {
    "google.subject"             = "assertion.sub"
    "attribute.actor"            = "assertion.actor"
    "attribute.repository"       = "assertion.repository"
    "attribute.repository_owner" = "assertion.repository_owner"
    "attribute.ref"              = "assertion.ref"
  }
  attribute_condition = "assertion.repository == \"${local.github_repository}\" && assertion.ref == \"refs/heads/main\""
  oidc {
    issuer_uri = "https://token.actions.githubusercontent.com"
  }

  depends_on = [google_project_service.apis]
}

resource "google_service_account_iam_member" "deployer_wif" {
  service_account_id = google_service_account.deployer.name
  role               = "roles/iam.workloadIdentityUser"
  member             = "principalSet://iam.googleapis.com/${google_iam_workload_identity_pool.github.name}/attribute.repository/${local.github_repository}"
}

resource "google_project_iam_member" "deployer" {
  for_each = local.deployer_roles

  project = var.project_id
  role    = each.value
  member  = "serviceAccount:${google_service_account.deployer.email}"

  depends_on = [google_project_service.apis]
}

resource "google_service_account_iam_member" "deployer_act_as_relay" {
  service_account_id = google_service_account.relay.name
  role               = "roles/iam.serviceAccountUser"
  member             = "serviceAccount:${google_service_account.deployer.email}"
}

resource "google_storage_bucket_iam_member" "deployer_state" {
  bucket = var.state_bucket
  role   = "roles/storage.admin"
  member = "serviceAccount:${google_service_account.deployer.email}"

  depends_on = [google_project_service.apis]
}

resource "google_artifact_registry_repository" "relay" {
  project       = var.project_id
  location      = var.region
  repository_id = var.repository_id
  format        = "DOCKER"

  depends_on = [google_project_service.apis]
}

resource "google_artifact_registry_repository_iam_member" "relay_reader" {
  project    = var.project_id
  location   = google_artifact_registry_repository.relay.location
  repository = google_artifact_registry_repository.relay.name
  role       = "roles/artifactregistry.reader"
  member     = "serviceAccount:${google_service_account.relay.email}"
}

resource "google_secret_manager_secret" "relay_secret" {
  project   = var.project_id
  secret_id = var.relay_secret_name

  replication {
    auto {}
  }

  depends_on = [google_project_service.apis]
}

resource "google_secret_manager_secret" "apns_key" {
  project   = var.project_id
  secret_id = var.apns_key_secret_name

  replication {
    auto {}
  }

  depends_on = [google_project_service.apis]
}

resource "google_secret_manager_secret_iam_member" "relay_secret" {
  project   = var.project_id
  secret_id = google_secret_manager_secret.relay_secret.secret_id
  role      = "roles/secretmanager.secretAccessor"
  member    = "serviceAccount:${google_service_account.relay.email}"
}

resource "google_secret_manager_secret_iam_member" "apns_key" {
  project   = var.project_id
  secret_id = google_secret_manager_secret.apns_key.secret_id
  role      = "roles/secretmanager.secretAccessor"
  member    = "serviceAccount:${google_service_account.relay.email}"
}

resource "google_cloud_run_v2_service" "relay" {
  count = local.create_service ? 1 : 0

  project             = var.project_id
  name                = var.service_name
  location            = var.region
  ingress             = "INGRESS_TRAFFIC_ALL"
  deletion_protection = false

  template {
    service_account = google_service_account.relay.email
    timeout         = "30s"

    containers {
      image = var.image

      ports {
        container_port = 8080
      }

      env {
        name  = "JATAYU_RELAY_BEHIND_PROXY"
        value = "1"
      }

      env {
        name  = "JATAYU_RELAY_APNS_KEY_ID"
        value = var.apns_key_id
      }

      env {
        name  = "JATAYU_RELAY_APNS_TEAM_ID"
        value = local.apns_team_id
      }

      env {
        name  = "JATAYU_RELAY_APNS_TOPIC"
        value = local.apns_topic
      }

      env {
        name = "JATAYU_RELAY_SECRET"
        value_source {
          secret_key_ref {
            secret  = google_secret_manager_secret.relay_secret.secret_id
            version = "latest"
          }
        }
      }

      env {
        name = "JATAYU_RELAY_APNS_KEY"
        value_source {
          secret_key_ref {
            secret  = google_secret_manager_secret.apns_key.secret_id
            version = "latest"
          }
        }
      }

      resources {
        limits = {
          cpu    = var.cpu
          memory = var.memory
        }
        cpu_idle = true
      }
    }

    scaling {
      min_instance_count = var.min_instances
      max_instance_count = 1
    }
  }

  traffic {
    type    = "TRAFFIC_TARGET_ALLOCATION_TYPE_LATEST"
    percent = 100
  }

  depends_on = [google_project_service.apis]
}

resource "google_cloud_run_v2_service_iam_member" "public" {
  count = local.create_service ? 1 : 0

  project  = var.project_id
  location = var.region
  name     = google_cloud_run_v2_service.relay[0].name
  role     = "roles/run.invoker"
  member   = "allUsers"
}
