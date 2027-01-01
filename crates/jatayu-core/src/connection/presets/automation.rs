//! Services that reach many others. They hold the sign-ins to those, which is
//! said in each one’s help.

use super::{Category::Automation, Preset};

pub(super) fn all() -> Vec<Preset> {
    vec![
        Preset::key(
            Automation,
            "zapier",
            "Zapier",
            "https://mcp.zapier.com/api/v1/connect",
            "Take actions in thousands of apps through your Zapier account.",
        )
        .also(&["automation"])
        .token("Connection token", "In the server you made there: Generate token.")
        .help(
            "Make a server at mcp.zapier.com first. Zapier holds the sign-ins to your other apps, \
             and what it runs uses your plan’s tasks.",
        )
        .docs("https://docs.zapier.com/mcp/get-started/connect/other"),
        Preset::sign_in(
            Automation,
            "make",
            "Make",
            "https://mcp.make.com",
            "Run your Make scenarios and manage your account.",
        )
        .also(&["Integromat"])
        .help(
            "Make holds the sign-ins to your other apps. A scenario has to be active and set to \
             run on demand.",
        )
        .docs("https://developers.make.com/mcp-server/connect-using-oauth"),
        Preset::key(
            Automation,
            "n8n",
            "n8n",
            "https://{host}/mcp-server/http",
            "Find, run, build and edit your workflows.",
        )
        .also(&["automation"])
        .gap("host", "n8n address", "Where you open n8n, like acme.app.n8n.cloud.")
        .token(
            "MCP access token",
            "In n8n: Instance settings → Instance-level MCP → Connect → API key.",
        )
        .help(
            "Turn on MCP access in your instance’s settings, and for each workflow you want used. \
             The sign-ins to your other apps are held there.",
        )
        .docs("https://docs.n8n.io/connect/connect-to-n8n-mcp-server"),
        Preset::sign_in(
            Automation,
            "ifttt",
            "IFTTT",
            "https://ifttt.com/mcp",
            "Create and run Applets across your services.",
        )
        .help("IFTTT holds the sign-ins to your other apps.")
        .docs("https://ifttt.com/mcp"),
        Preset::sign_in(
            Automation,
            "composio",
            "Composio",
            "https://connect.composio.dev/mcp",
            "Use many apps through one Composio account.",
        )
        .also(&["Composio Connect"])
        .help("Composio holds the sign-ins to your other apps.")
        .docs("https://docs.composio.dev/docs/composio-connect"),
        Preset::sign_in(
            Automation,
            "activepieces",
            "Activepieces",
            "https://cloud.activepieces.com/mcp/platform",
            "Build and test flows and manage tables.",
        )
        .help("Activepieces holds the sign-ins to your other apps.")
        .docs("https://www.activepieces.com/docs/mcp/overview"),
        Preset::sign_in(
            Automation,
            "gumloop",
            "Gumloop",
            "https://mcp.gumloop.com/gumloop/mcp",
            "Manage and run your Gumloop workflows and agents.",
        )
        .help("Gumloop holds the sign-ins to your other apps.")
        .docs("https://docs.gumloop.com/mcp-server/overview"),
        Preset::sign_in(
            Automation,
            "lindy",
            "Lindy",
            "https://api.lindy.ai/mcp",
            "Work with your Lindy workspace and apps.",
        )
        .help(
            "Your workspace needs the AI apps setting. Lindy holds the sign-ins to your other \
             apps.",
        )
        .docs("https://docs.lindy.ai/integrations/lindy-mcp-server"),
        Preset::sign_in(
            Automation,
            "workato",
            "Workato",
            "https://app.workato.com/airo_mcp",
            "Build and manage Workato recipes and connectors.",
        )
        .places(&[
            ("United States", "https://app.workato.com/airo_mcp"),
            ("Europe", "https://app.eu.workato.com/airo_mcp"),
            ("Japan", "https://app.jp.workato.com/airo_mcp"),
            ("Singapore", "https://app.sg.workato.com/airo_mcp"),
            ("Australia", "https://app.au.workato.com/airo_mcp"),
            ("Israel", "https://app.il.workato.com/airo_mcp"),
            ("Korea", "https://app.kr.workato.com/airo_mcp"),
            ("United Kingdom", "https://app.uk.workato.com/airo_mcp"),
            ("Developer sandbox", "https://app.trial.workato.com/airo_mcp"),
        ])
        .help("Workato holds the sign-ins to your other apps.")
        .docs("https://docs.workato.com/en/airo/mcp.html"),
    ]
}
