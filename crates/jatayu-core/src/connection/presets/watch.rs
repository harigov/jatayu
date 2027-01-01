//! Whether what runs is well.

use super::{Category::Watch, Preset};

pub(super) fn all() -> Vec<Preset> {
    vec![
        Preset::key(
            Watch,
            "datadog",
            "Datadog",
            "https://mcp.datadoghq.com/v1/mcp",
            "Logs, metrics, traces, monitors, incidents and dashboards.",
        )
        .also(&["monitoring", "APM"])
        .places(&[
            ("US1", "https://mcp.datadoghq.com/v1/mcp"),
            ("US3", "https://mcp.us3.datadoghq.com/v1/mcp"),
            ("US5", "https://mcp.us5.datadoghq.com/v1/mcp"),
            ("EU1", "https://mcp.datadoghq.eu/v1/mcp"),
            ("AP1", "https://mcp.ap1.datadoghq.com/v1/mcp"),
            ("AP2", "https://mcp.ap2.datadoghq.com/v1/mcp"),
            ("UK1", "https://mcp.uk1.datadoghq.com/v1/mcp"),
        ])
        .token("Personal access token", "In Datadog: your personal settings → Access Tokens.")
        .help(
            "To choose which tools it offers, add ?toolsets=… to the server address under \
             Advanced.",
        )
        .docs("https://docs.datadoghq.com/mcp_server/setup/"),
        Preset::sign_in(
            Watch,
            "sentry",
            "Sentry",
            "https://mcp.sentry.dev/mcp",
            "Look into errors and issues in your projects.",
        )
        .also(&["errors", "crashes"])
        .docs("https://docs.sentry.io/product/sentry-mcp/"),
        Preset::sign_in(
            Watch,
            "grafana-cloud",
            "Grafana Cloud",
            "https://mcp.grafana.com/mcp",
            "Query dashboards, metrics, logs and alerts.",
        )
        .also(&["prometheus", "loki"])
        .help("You need a Grafana Assistant role.")
        .docs("https://grafana.com/docs/grafana-cloud/ai-tools/mcp-servers/cloud-mcp/"),
        Preset::sign_in(
            Watch,
            "pagerduty",
            "PagerDuty",
            "https://mcp.pagerduty.com/mcp",
            "Check incidents, services and who is on call.",
        )
        .also(&["on call", "incidents"])
        .places(&[
            ("United States", "https://mcp.pagerduty.com/mcp"),
            ("Europe", "https://mcp.eu.pagerduty.com/mcp"),
        ])
        .own_app(
            "From your app’s page in PagerDuty.",
            Some("Shown once, when you register the app."),
        )
        .help(
            "PagerDuty signs in only through an app of your own. Register an OAuth app there with \
             the return address below.",
        )
        .docs("https://docs.pagerduty.com/ai-automation/advance/pagerduty-mcp-server"),
        Preset::sign_in(
            Watch,
            "new-relic",
            "New Relic",
            "https://mcp.newrelic.com/mcp/",
            "Query your telemetry, alerts and incidents.",
        )
        .places(&[
            ("United States", "https://mcp.newrelic.com/mcp/"),
            ("Europe", "https://mcp.eu.newrelic.com/mcp/"),
        ])
        .docs("https://docs.newrelic.com/docs/agentic-ai/mcp/setup/"),
        Preset::key(
            Watch,
            "splunk",
            "Splunk",
            "https://{host}/services/mcp",
            "Search your Splunk data.",
        )
        .gap(
            "host",
            "Splunk address",
            "The host and port from the MCP Server app, like acme.splunkcloud.com:8089.",
        )
        .token("Token", "From the MCP Server app in your Splunk.")
        .help("A Splunk admin installs the MCP Server app first.")
        .docs(
            "https://help.splunk.com/en/splunk-cloud-platform/mcp-server-for-splunk-platform/2.2/set-up-and-connect-to-splunk-mcp-server/connecting-to-the-mcp-server-and-settings",
        ),
        Preset::key(
            Watch,
            "dynatrace",
            "Dynatrace",
            "https://{environment}.apps.dynatrace.com/platform-reserved/mcp-gateway/v0.1/servers/dynatrace-mcp/mcp",
            "Ask about problems, logs and metrics.",
        )
        .gap(
            "environment",
            "Dynatrace address",
            "Where you open Dynatrace, like abc12345.apps.dynatrace.com.",
        )
        .token("Platform token", "In your Dynatrace account’s settings, under Platform tokens.")
        .help("The token needs the MCP gateway scopes, and the ones for the data you want read.")
        .docs("https://docs.dynatrace.com/docs/dynatrace-intelligence/dynatrace-mcp"),
        Preset::sign_in(
            Watch,
            "honeycomb",
            "Honeycomb",
            "https://mcp.honeycomb.io/mcp",
            "Query traces, boards and alerts.",
        )
        .places(&[
            ("United States", "https://mcp.honeycomb.io/mcp"),
            ("Europe", "https://mcp.eu1.honeycomb.io/mcp"),
        ])
        .help("A team owner turns on Honeycomb Intelligence first.")
        .docs("https://docs.honeycomb.io/integrations/mcp/configuration-guide/"),
        Preset::open(
            Watch,
            "elastic",
            "Elastic",
            "https://{host}/api/agent_builder/mcp",
            "Search and query your Elasticsearch data.",
        )
        .also(&["elasticsearch", "kibana"])
        .gap("host", "Kibana address", "Where you open Kibana.")
        .header("Authorization", "API key", "Made in Kibana. Type “ApiKey ”, then the encoded key.")
        .help("Needs Kibana 9.2 or later, on a plan with Agent Builder.")
        .docs("https://www.elastic.co/docs/explore-analyze/ai-features/agent-builder/mcp-server"),
        Preset::sign_in(
            Watch,
            "axiom",
            "Axiom",
            "https://mcp.axiom.co/mcp",
            "Query logs and events and check monitors.",
        )
        .places(&[
            ("United States", "https://mcp.axiom.co/mcp"),
            ("Europe", "https://mcp.eu.axiom.co/mcp"),
        ])
        .docs("https://axiom.co/docs/console/intelligence/mcp-server"),
        Preset::sign_in(
            Watch,
            "better-stack",
            "Better Stack",
            "https://mcp.betterstack.com",
            "Check uptime, incidents and logs.",
        )
        .also(&["logtail", "better uptime"])
        .docs("https://betterstack.com/docs/mcp/"),
        Preset::sign_in(
            Watch,
            "bugsnag",
            "BugSnag",
            "https://bugsnag.mcp.smartbear.com/mcp",
            "Look into errors and releases in your projects.",
        )
        .also(&["insight hub", "smartbear"])
        .docs("https://github.com/SmartBear/smartbear-mcp"),
        Preset::sign_in(
            Watch,
            "checkly",
            "Checkly",
            "https://api.checklyhq.com/mcp",
            "Review your monitoring checks and their results.",
        )
        .also(&["synthetic monitoring"])
        .docs("https://www.checklyhq.com/docs/ai/mcp-server/"),
        Preset::sign_in(
            Watch,
            "cloudflare-observability",
            "Cloudflare Observability",
            "https://observability.mcp.cloudflare.com/mcp",
            "Read logs and metrics from your Cloudflare Workers.",
        )
        .also(&["workers logs"])
        .docs(
            "https://developers.cloudflare.com/agents/model-context-protocol/cloudflare/servers-for-cloudflare/",
        ),
        Preset::sign_in(
            Watch,
            "coralogix",
            "Coralogix",
            "https://api.coralogix.com/mgmt/api/v1/mcp",
            "Query logs, metrics and traces.",
        )
        .places(&[
            ("EU1", "https://api.coralogix.com/mgmt/api/v1/mcp"),
            ("EU2", "https://api.eu2.coralogix.com/mgmt/api/v1/mcp"),
            ("US2", "https://api.us2.coralogix.com/mgmt/api/v1/mcp"),
        ])
        .docs("https://coralogix.com/docs/user-guides/mcp-server/setup/"),
        Preset::sign_in(
            Watch,
            "fullstory",
            "Fullstory",
            "https://api.fullstory.com/mcp/fullstory",
            "Ask about user sessions and how people use your product.",
        )
        .also(&["session replay"])
        .places(&[
            ("United States", "https://api.fullstory.com/mcp/fullstory"),
            ("Europe", "https://api.eu1.fullstory.com/mcp/fullstory"),
        ])
        .help("StoryAI has to be on for your account. You sign in again every 30 days.")
        .docs("https://developer.fullstory.com/mcp/authentication/"),
        Preset::sign_in(
            Watch,
            "google-cloud-logging",
            "Google Cloud Logging",
            "https://logging.googleapis.com/mcp",
            "Search your Google Cloud logs.",
        )
        .also(&["gcp", "stackdriver"])
        .google_cloud("the Cloud Logging API", ""),
        Preset::sign_in(
            Watch,
            "google-cloud-monitoring",
            "Google Cloud Monitoring",
            "https://monitoring.googleapis.com/mcp",
            "Read metrics and alerts from Google Cloud.",
        )
        .also(&["gcp"])
        .google_cloud("the Cloud Monitoring API", ""),
        Preset::key(
            Watch,
            "incident-io",
            "incident.io",
            "https://mcp.incident.io/mcp",
            "Look up incidents, alerts and on-call schedules.",
        )
        .token("API key", "In incident.io: Settings → API keys.")
        .docs("https://docs.incident.io/ai/remote-mcp"),
        Preset::sign_in(
            Watch,
            "logfire",
            "Logfire",
            "https://logfire-us.pydantic.dev/mcp",
            "Query your application’s traces and logs.",
        )
        .also(&["Pydantic"])
        .places(&[
            ("United States", "https://logfire-us.pydantic.dev/mcp"),
            ("Europe", "https://logfire-eu.pydantic.dev/mcp"),
        ])
        .docs("https://pydantic.dev/docs/logfire/guides/mcp-server/"),
        Preset::sign_in(
            Watch,
            "logrocket",
            "LogRocket",
            "https://mcp.logrocket.com/mcp",
            "Find sessions and see what your users ran into.",
        )
        .also(&["session replay"])
        .docs("https://docs.logrocket.com/docs/mcp"),
        Preset::program(
            Watch,
            "rollbar",
            "Rollbar",
            "npx",
            &["-y", "@rollbar/mcp-server"],
            "Look into errors, items and deploys.",
        )
        .env(
            "ROLLBAR_ACCESS_TOKEN",
            "Project access token",
            "In your Rollbar project: Settings → Project Access Tokens.",
        )
        .help("Needs Node.js. Each token is for one project.")
        .docs("https://github.com/rollbar/rollbar-mcp-server"),
        Preset::sign_in(
            Watch,
            "rootly",
            "Rootly",
            "https://mcp.rootly.com/mcp",
            "Check incidents, alerts and on-call schedules.",
        )
        .docs("https://docs.rootly.com/integrations/mcp-server"),
        Preset::sign_in(
            Watch,
            "uptimerobot",
            "UptimeRobot",
            "https://mcp.uptimerobot.com/mcp",
            "Check and manage your uptime monitors.",
        )
        .docs("https://uptimerobot.com/mcp/"),
    ]
}
