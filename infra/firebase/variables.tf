variable "project" {
  description = "The Firebase/GCP project id that holds the Android app."
  type        = string
  default     = "jatayu-cloud"
}

variable "android_package" {
  description = "The Android app's package name, which FCM uses as the topic."
  type        = string
  default     = "app.jatayu.Jatayu"
}

variable "relay_service_account" {
  description = "The service account the push relay runs as. Empty: jatayu-relay@PROJECT, the one deploy/cloud-run.sh makes."
  type        = string
  default     = ""
}
