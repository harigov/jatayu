output "JATAYU_FIREBASE_APP_ID" {
  description = "The Android app's Firebase app id."
  value       = google_firebase_android_app.default.app_id
}

output "JATAYU_FIREBASE_API_KEY" {
  description = "The Android app's Firebase API key, from its config file."
  value       = jsondecode(base64decode(data.google_firebase_android_app_config.default.config_file_contents)).client[0].api_key[0].current_key
}

output "JATAYU_FIREBASE_PROJECT_ID" {
  description = "The Firebase project id to build the Android app with."
  value       = var.project
}

output "JATAYU_FIREBASE_SENDER_ID" {
  description = "The project number FCM calls the sender id."
  value       = data.google_project.current.number
}

output "JATAYU_RELAY_FCM_PROJECT" {
  description = "The project id to redeploy the push relay with, so it can send through FCM."
  value       = var.project
}
