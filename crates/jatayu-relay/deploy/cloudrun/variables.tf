variable "project_id" {
  type    = string
  default = "personal-cloud-371006"
}

variable "region" {
  type    = string
  default = "us-central1"
}

variable "service_name" {
  type    = string
  default = "jatayu-relay"
}

variable "repository_id" {
  type    = string
  default = "jatayu-relay"
}

variable "state_bucket" {
  type    = string
  default = "personal-cloud-371006-jatayu-relay-tfstate"
}

variable "relay_secret_name" {
  type    = string
  default = "jatayu-relay-secret"
}

variable "apns_key_secret_name" {
  type    = string
  default = "jatayu-relay-apns-key"
}

variable "apns_key_id" {
  type = string
  validation {
    condition     = can(regex("^[A-Za-z0-9]{10}$", var.apns_key_id))
    error_message = "apns_key_id must be the 10-letter Apple key id."
  }
}

variable "image" {
  type    = string
  default = ""
}

variable "min_instances" {
  type    = number
  default = 0
  validation {
    condition     = var.min_instances == 0 || var.min_instances == 1
    error_message = "min_instances must be 0 or 1: the relay keeps its rate limits in memory."
  }
}

variable "cpu" {
  type    = string
  default = "0.5"
}

variable "memory" {
  type    = string
  default = "256Mi"
}
