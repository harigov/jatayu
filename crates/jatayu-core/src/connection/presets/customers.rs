//! Sales, support and marketing.

use super::{Category::Customers, Preset};

pub(super) fn all() -> Vec<Preset> {
    vec![
        Preset::sign_in(
            Customers,
            "salesforce",
            "Salesforce",
            "https://api.salesforce.com/platform/mcp/v1/platform/sobject-all",
            "Read, create and update records in your Salesforce org.",
        )
        .also(&["CRM", "Sales Cloud", "Service Cloud"])
        .places(&[
            ("Production", "https://api.salesforce.com/platform/mcp/v1/platform/sobject-all"),
            ("Sandbox or scratch org", "https://api.salesforce.com/platform/mcp/v1/sandbox/platform/sobject-all"),
        ])
        .own_app("The agent’s consumer key, from your Salesforce admin.", None)
        .id_called("Consumer key")
        .help(
            "A Salesforce admin turns on the MCP server in Setup, and registers Jatayu as an agent \
             in the Headless Toolkit App with the return address below. A production org needs \
             usage-based billing on.",
        )
        .docs("https://developer.salesforce.com/docs/platform/hosted-mcp-servers/guide/claude.md"),
        Preset::sign_in(
            Customers,
            "hubspot",
            "HubSpot",
            "https://mcp.hubspot.com",
            "Search and update contacts, companies, deals and tickets.",
        )
        .also(&["CRM"])
        .own_app("From your MCP connector’s page in HubSpot.", Some("From the same page."))
        .help(
            "HubSpot signs in only through an app of your own. Under Development → MCP Connectors, \
             make one with the return address below.",
        )
        .docs(
            "https://developers.hubspot.com/docs/apps/developer-platform/build-apps/integrate-with-the-remote-hubspot-mcp-server",
        ),
        Preset::sign_in(
            Customers,
            "apollo",
            "Apollo.io",
            "https://mcp.apollo.io/mcp",
            "Find prospects, enrich contacts and manage sequences.",
        )
        .also(&["sales", "prospecting"])
        .help("Some actions use credits.")
        .docs("https://docs.apollo.io/docs/apollo-mcp"),
        Preset::key(
            Customers,
            "intercom",
            "Intercom",
            "https://mcp.intercom.com/mcp",
            "Search conversations and contacts in your inbox.",
        )
        .also(&["Fin"])
        .places(&[
            ("United States", "https://mcp.intercom.com/mcp"),
            ("Europe", "https://mcp.eu.intercom.com/mcp"),
        ])
        .token("Access token", "From an app you make in Intercom’s Developer Hub.")
        .help("Workspaces in Australia aren’t supported.")
        .docs("https://developers.intercom.com/docs/guides/mcp"),
        Preset::sign_in(
            Customers,
            "pipedrive",
            "Pipedrive",
            "https://mcp.pipedrive.ai/mcp",
            "Look up and update deals, contacts and activities.",
        )
        .also(&["CRM"])
        .docs("https://www.pipedrive.com/en/features/mcp-server"),
        Preset::sign_in(
            Customers,
            "attio",
            "Attio",
            "https://mcp.attio.com/mcp",
            "Search and update records, notes and tasks in your CRM.",
        )
        .also(&["CRM"])
        .docs("https://docs.attio.com/mcp/overview"),
        Preset::sign_in(
            Customers,
            "mailchimp",
            "Mailchimp",
            "https://mcp.mailchimp.com/mcp",
            "Manage audiences and campaigns and read reports.",
        )
        .also(&["Intuit"])
        .help("You choose what Jatayu may read, write and send when you sign in.")
        .docs("https://mailchimp.com/developer/mcp/guides/connect"),
        Preset::sign_in(
            Customers,
            "servicenow",
            "ServiceNow",
            "https://{instance}.service-now.com/sncapps/mcp-server/mcp/{server}",
            "Use the tools your ServiceNow admin has published.",
        )
        .gap(
            "instance",
            "ServiceNow address",
            "Where you open ServiceNow, like acme.service-now.com.",
        )
        .gap(
            "server",
            "MCP server",
            "Its name in the MCP Server Console, like sn_mcp_server_default.",
        )
        .own_app("From the integration your admin made.", Some("From the same place."))
        .help(
            "An admin makes an OAuth authorization code integration with the return address below, \
             the token format JWT and no limit on auth scopes.",
        )
        .docs(
            "https://www.servicenow.com/docs/r/intelligent-experiences/create-oauth-inbound-integration-mcp-client.html",
        ),
        Preset::program(
            Customers,
            "google-analytics",
            "Google Analytics",
            "pipx",
            &["run", "analytics-mcp"],
            "Run reports on your website and app analytics.",
        )
        .also(&["GA4"])
        .env(
            "GOOGLE_APPLICATION_CREDENTIALS",
            "Credentials file",
            "The path of the file gcloud writes when you sign in with the analytics.readonly \
             scope.",
        )
        .plain()
        .env(
            "GOOGLE_CLOUD_PROJECT",
            "Google Cloud project ID",
            "The project where you turned on the two APIs.",
        )
        .plain()
        .help(
            "Needs pipx, and the Google Cloud CLI to make the credentials. Turn on the Analytics \
             Admin and Data APIs in a Google Cloud project first.",
        )
        .docs("https://developers.google.com/analytics/devguides/MCP"),
        Preset::sign_in(
            Customers,
            "mixpanel",
            "Mixpanel",
            "https://mcp.mixpanel.com/mcp",
            "Query events, funnels and retention.",
        )
        .places(&[
            ("United States", "https://mcp.mixpanel.com/mcp"),
            ("Europe", "https://mcp-eu.mixpanel.com/mcp"),
            ("India", "https://mcp-in.mixpanel.com/mcp"),
        ])
        .docs("https://docs.mixpanel.com/docs/mcp"),
        Preset::sign_in(
            Customers,
            "posthog",
            "PostHog",
            "https://mcp.posthog.com/mcp",
            "Query analytics, feature flags, experiments and errors.",
        )
        .places(&[
            ("United States", "https://mcp.posthog.com/mcp"),
            ("Europe", "https://mcp-eu.posthog.com/mcp"),
        ])
        .docs("https://posthog.com/docs/model-context-protocol"),
        Preset::sign_in(
            Customers,
            "amplitude",
            "Amplitude",
            "https://mcp.amplitude.com/mcp",
            "Query product analytics, charts and dashboards.",
        )
        .places(&[
            ("United States", "https://mcp.amplitude.com/mcp"),
            ("Europe", "https://mcp.eu.amplitude.com/mcp"),
        ])
        .docs("https://amplitude.com/docs/amplitude-ai/amplitude-mcp"),
        Preset::sign_in(
            Customers,
            "clay",
            "Clay",
            "https://api.clay.com/v3/mcp",
            "Find and enrich people and companies.",
        )
        .help("Lookups use credits.")
        .docs("https://university.clay.com/docs/connect-to-clay-mcp"),
        Preset::sign_in(
            Customers,
            "gong",
            "Gong",
            "https://mcp.gong.io/mcp",
            "Ask about sales calls, accounts and deals.",
        )
        .own_app("From the integration your Gong admin made.", Some("From the same place."))
        .help(
            "A Gong tech admin makes an MCP server integration, of type Manual, with the return \
             address below. Needs a paid seat and Gong credits.",
        )
        .docs("https://help.gong.io/docs/create-an-integration-to-connect-to-the-mcp-server"),
        Preset::sign_in(
            Customers,
            "klaviyo",
            "Klaviyo",
            "https://mcp.klaviyo.com/mcp",
            "Check campaign results and manage lists and flows.",
        )
        .help("Your role needs access to Integrations.")
        .docs("https://developers.klaviyo.com/en/docs/connect_to_the_klaviyo_mcp_server"),
        Preset::sign_in(
            Customers,
            "activecampaign",
            "ActiveCampaign",
            "https://mcp.app-us1.com/http",
            "Manage contacts, campaigns, automations and deals.",
        )
        .help("It asks for your account name: the part before .activehosted.com.")
        .docs(
            "https://help.activecampaign.com/hc/en-us/articles/32469446973468-Connect-the-ActiveCampaign-MCP-Server-to-any-AI-tool",
        ),
        Preset::key(
            Customers,
            "affinity",
            "Affinity",
            "https://mcp.affinity.co/mcp",
            "Look up people, companies and deal pipelines.",
        )
        .also(&["Affinity CRM"])
        .token("API key", "In Affinity: Settings → Manage Apps.")
        .help("Needs a Scale, Advanced or Enterprise plan.")
        .docs("https://developer.affinity.co/pages/mcp/authentication"),
        Preset::sign_in(
            Customers,
            "ahrefs",
            "Ahrefs",
            "https://api.ahrefs.com/mcp/mcp",
            "Research keywords, backlinks and site traffic.",
        )
        .also(&["SEO"])
        .help("Needs a Lite plan or higher.")
        .docs("https://docs.ahrefs.com/mcp/docs/introduction"),
        Preset::sign_in(
            Customers,
            "beehiiv",
            "beehiiv",
            "https://mcp.beehiiv.com/mcp",
            "Work on newsletter posts and see subscriber results.",
        )
        .help("On a free plan it can read but not change anything.")
        .docs("https://www.beehiiv.com/support/article/39255979546263"),
        Preset::sign_in(
            Customers,
            "bitly",
            "Bitly",
            "https://api-ssl.bitly.com/v4/mcp",
            "Shorten links and check their clicks.",
        )
        .docs("https://dev.bitly.com/bitly-mcp/"),
        Preset::sign_in(
            Customers,
            "braze",
            "Braze",
            "https://mcp.braze.com/mcp",
            "Check campaigns, Canvases, segments and analytics.",
        )
        .places(&[
            ("United States", "https://mcp.braze.com/mcp"),
            ("Europe", "https://mcp.braze.eu/mcp"),
        ])
        .told_beforehand()
        .help(
            "A company admin turns on MCP sign-in and allows the return address below first. It \
             doesn’t work with a free trial.",
        )
        .docs("https://www.braze.com/docs/user_guide/brazeai/mcp_server/setup/"),
        Preset::sign_in(
            Customers,
            "brevo",
            "Brevo",
            "https://mcp.brevo.com/v1/brevo/mcp",
            "Manage contacts, email campaigns and CRM deals.",
        )
        .also(&["Sendinblue"])
        .docs("https://developers.brevo.com/docs/mcp-protocol"),
        Preset::sign_in(
            Customers,
            "buffer",
            "Buffer",
            "https://mcp.buffer.com/mcp",
            "Schedule and edit social posts and see how they did.",
        )
        .docs("https://developers.buffer.com/guides/integrations/mcp.html"),
        Preset::sign_in(
            Customers,
            "canny",
            "Canny",
            "https://api.canny.io/api/mcp/v1",
            "Search and manage product feedback and ideas.",
        )
        .help("The workspace’s owner installs it once. Then you sign in.")
        .docs("https://help.canny.io/en/articles/13063190-mcp-server"),
        Preset::sign_in(
            Customers,
            "close",
            "Close",
            "https://mcp.close.com/mcp",
            "Search leads, log activity and update opportunities.",
        )
        .also(&["Close CRM"])
        .docs("https://developer.close.com/mcp"),
        Preset::sign_in(
            Customers,
            "crunchbase",
            "Crunchbase",
            "https://mcp.crunchbase.com",
            "Research companies, funding rounds and investors.",
        )
        .help("How much it shows depends on your plan.")
        .docs("https://data.crunchbase.com/docs/mcp-overview"),
        Preset::sign_in(
            Customers,
            "customer-io",
            "Customer.io",
            "https://mcp.customer.io/mcp",
            "Explore audiences, campaigns and delivery results.",
        )
        .places(&[
            ("United States", "https://mcp.customer.io/mcp"),
            ("Europe", "https://mcp-eu.customer.io/mcp"),
        ])
        .docs("https://docs.customer.io/ai/mcp/get-started/"),
        Preset::key(
            Customers,
            "dovetail",
            "Dovetail",
            "https://dovetail.com/api/mcp",
            "Search research data, highlights and insights.",
        )
        .token("API token", "In your Dovetail account’s settings.")
        .docs("https://developers.dovetail.com/docs/mcp"),
        Preset::sign_in(
            Customers,
            "folk",
            "folk",
            "https://mcp.folk.app/mcp",
            "Search and update contacts, companies and notes.",
        )
        .also(&["folk CRM"])
        .docs("https://developer.folk.app/mcp/connect"),
        Preset::open(
            Customers,
            "freshdesk",
            "Freshdesk",
            "https://{account}.freshdesk.com/mcp",
            "Find, reply to and update support tickets.",
        )
        .also(&["Freshworks", "help desk"])
        .gap("account", "Freshdesk address", "Where you open Freshdesk, like acme.freshdesk.com.")
        .header("Authorization", "API key", "In your Freshdesk profile’s settings.")
        .help("Needs a Growth plan or higher. It doesn’t work with a web address of your own.")
        .docs("https://support.freshdesk.com/support/solutions/articles/50000012670"),
        Preset::sign_in(
            Customers,
            "gorgias",
            "Gorgias",
            "https://mcp.gorgias.com/mcp",
            "Look up and manage support tickets and customers.",
        )
        .docs("https://docs.gorgias.com/en-US/connect-your-ai-assistant-to-gorgias-6310546"),
        Preset::sign_in(
            Customers,
            "help-scout",
            "Help Scout",
            "https://mcp.helpscout.net/mcp",
            "Search support conversations and pull reports.",
        )
        .help("Needs a paid plan. Reports need Plus or Pro.")
        .docs(
            "https://docs.helpscout.com/article/1779-connect-your-ai-agent-with-help-scout-to-search-conversations-and-pull-reports",
        ),
        Preset::sign_in(
            Customers,
            "hootsuite",
            "Hootsuite",
            "https://mcp.hootsuite.com/perch",
            "Plan social posts and check how they performed.",
        )
        .help("Connect your social accounts in Hootsuite first.")
        .docs("https://www.hootsuite.com/integrations/mcp"),
        Preset::sign_in(
            Customers,
            "hunter",
            "Hunter",
            "https://mcp.hunter.io/mcp",
            "Find and verify work email addresses.",
        )
        .also(&["Hunter.io", "email finder"])
        .help("Lookups use your plan’s credits.")
        .docs("https://hunter.io/mcp"),
        Preset::sign_in(
            Customers,
            "instantly",
            "Instantly",
            "https://mcp.instantly.ai/mcp",
            "Manage email outreach campaigns, leads and replies.",
        )
        .help("Needs an Outreach or bundle plan.")
        .docs("https://developer.instantly.ai/mcp/authentication"),
        Preset::sign_in(
            Customers,
            "kit",
            "Kit",
            "https://app.kit.com/mcp",
            "Manage subscribers, sequences, broadcasts and tags.",
        )
        .also(&["ConvertKit"])
        .help("Needs a paid plan.")
        .docs(
            "https://help.kit.com/en/articles/14827557-how-to-connect-the-kit-mcp-to-your-ai-tools",
        ),
        Preset::sign_in(
            Customers,
            "lemlist",
            "lemlist",
            "https://app.lemlist.com/mcp",
            "Manage outreach campaigns and leads.",
        )
        .docs("https://developer.lemlist.com/mcp/setup"),
        Preset::sign_in(
            Customers,
            "linktree",
            "Linktree",
            "https://mcp.linktr.ee/mcp",
            "Edit your links and check their analytics.",
        )
        .help("Meant for Linktree’s Premium plans.")
        .docs("https://linktr.ee/help/articles/15551042-how-to-manage-your-linktree-with-ai-tools"),
        Preset::sign_in(
            Customers,
            "loops",
            "Loops",
            "https://mcp.loops.so",
            "Manage contacts, emails and campaigns.",
        )
        .docs("https://loops.so/docs/mcp-server"),
        Preset::open(
            Customers,
            "lusha",
            "Lusha",
            "https://mcp.lusha.com",
            "Find contact details and company information.",
        )
        .header("x-api-key", "API key", "At dashboard.lusha.com: API → Manage API keys.")
        .help("Needs MCP access on your account. Lookups use credits.")
        .docs("https://docs.lusha.com/user-guide/mcp/lusha-model-context-protocol-mcp-server"),
        Preset::key(
            Customers,
            "meta-ads",
            "Meta Ads",
            "https://mcp.facebook.com/ads",
            "Check and manage your Facebook and Instagram ads.",
        )
        .also(&["Facebook Ads", "Instagram Ads"])
        .token("Access token", "In your Meta Business settings, under System users.")
        .help(
            "Needs a Meta developer app of your own, and a token with the ads_mcp_management and \
             ads_read permissions.",
        )
        .docs(
            "https://developers.facebook.com/documentation/ads-commerce/ads-ai-connectors/ads-mcp-server/ads-mcp-server-get-started",
        ),
        Preset::program(
            Customers,
            "microsoft-clarity",
            "Microsoft Clarity",
            "npx",
            &["-y", "@microsoft/clarity-mcp-server"],
            "Ask about heatmaps, recordings and site traffic.",
        )
        .help("Needs Node.js. A sign-in opens in the browser the first time it is used.")
        .docs("https://github.com/microsoft/clarity-mcp-server"),
        Preset::sign_in(
            Customers,
            "microsoft-dynamics-365",
            "Microsoft Dynamics 365",
            "https://{org}.dynamics.com/api/mcp",
            "Read and update records in your Dataverse tables.",
        )
        .also(&["Dataverse", "CRM"])
        .gap("org", "Dynamics address", "Where you open Dynamics, like contoso.crm.dynamics.com.")
        .own_app("The app’s Application (client) ID in Microsoft Entra.", None)
        .id_called("Application ID")
        .help(
            "An admin registers an app in Microsoft Entra with the mcp.tools permission and the \
             return address below, then turns on the Dataverse MCP server and allows that app.",
        )
        .docs(
            "https://learn.microsoft.com/en-us/power-apps/maker/data-platform/data-platform-mcp-other-clients",
        ),
        Preset::sign_in(
            Customers,
            "moz",
            "Moz",
            "https://api.moz.com/mcp/v1/data",
            "Look up site metrics, links, keywords and rankings.",
        )
        .also(&["SEO", "Moz Pro"])
        .help("Needs a Moz API subscription. While in beta, only for the account’s owner.")
        .docs("https://moz.com/api/docs/guides/mcp-servers"),
        Preset::sign_in(
            Customers,
            "outreach",
            "Outreach",
            "https://api.outreach.io/mcp/",
            "Look up prospects, accounts, sequences and engagement.",
        )
        .help("Needs the Amplify add-on, and an admin to turn on the MCP server.")
        .docs("https://developers.outreach.io/mcp-server/authentication"),
        Preset::sign_in(
            Customers,
            "pendo",
            "Pendo",
            "https://app.pendo.io/mcp/v0/shttp",
            "Ask about product usage, guides and feedback.",
        )
        .places(&[
            ("United States", "https://app.pendo.io/mcp/v0/shttp"),
            ("United States (us1)", "https://us1.app.pendo.io/mcp/v0/shttp"),
            ("Europe", "https://app.eu.pendo.io/mcp/v0/shttp"),
            ("Japan", "https://app.jpn.pendo.io/mcp/v0/shttp"),
            ("Australia", "https://app.au.pendo.io/mcp/v0/shttp"),
        ])
        .help("An admin turns on AI access in the subscription’s settings first.")
        .docs("https://support.pendo.io/hc/en-us/articles/41102236924955"),
        Preset::sign_in(
            Customers,
            "plain",
            "Plain",
            "https://mcp.plain.com/mcp",
            "Search and handle customer support threads.",
        )
        .docs("https://www.plain.com/docs/agents/mcp-server"),
        Preset::sign_in(
            Customers,
            "pylon",
            "Pylon",
            "https://mcp.usepylon.com",
            "Read and update support issues, accounts and knowledge articles.",
        )
        .places(&[
            ("United States", "https://mcp.usepylon.com"),
            ("Europe", "https://mcp.eu.usepylon.com"),
        ])
        .help("Your role needs the MCP Access permission.")
        .docs("https://docs.usepylon.com/pylon-docs/integrations/pylon-mcp"),
        Preset::sign_in(
            Customers,
            "semrush",
            "Semrush",
            "https://mcp.semrush.com/v1/mcp",
            "Research keywords, competitors and site traffic.",
        )
        .also(&["SEO"])
        .help("Needs a paid plan.")
        .docs("https://developer.semrush.com/api/introduction/semrush-mcp/"),
        Preset::open(
            Customers,
            "similarweb",
            "Similarweb",
            "https://mcp.similarweb.com",
            "Compare website traffic and market data.",
        )
        .header("api-key", "API key", "In your Similarweb account’s settings.")
        .help("Needs an API, Business or Enterprise plan.")
        .docs("https://developers.similarweb.com/docs/similarweb-mcp"),
        Preset::sign_in(
            Customers,
            "substack",
            "Substack",
            "https://mcp.substack.com/api/v1/mcp",
            "Read your publication’s subscribers, revenue and post results.",
        )
        .help("Only for admins of a Bestseller publication. It reads numbers and can’t publish.")
        .docs("https://support.substack.com/hc/en-us/articles/50834026608916"),
        Preset::sign_in(
            Customers,
            "supermetrics",
            "Supermetrics",
            "https://mcp.supermetrics.com/mcp",
            "Pull marketing data from your ad and analytics accounts.",
        )
        .help("Needs a subscription with API access.")
        .docs("https://docs.supermetrics.com/docs/supermetrics-mcp-server"),
        Preset::sign_in(
            Customers,
            "tiktok-ads",
            "TikTok Ads",
            "https://business-api.tiktok.com/open_mcp/tt-ads-mcp-layer",
            "Check and manage your TikTok ad campaigns.",
        )
        .also(&["TikTok for Business"])
        .docs("https://ads.tiktok.com/resources/help/article/about-tiktok-for-business-mcp-server"),
        Preset::sign_in(
            Customers,
            "typefully",
            "Typefully",
            "https://mcp.typefully.com/mcp",
            "Draft and schedule posts for X, LinkedIn, Threads and Bluesky.",
        )
        .also(&["Bluesky", "LinkedIn", "Threads", "Mastodon"])
        .docs("https://support.typefully.com/en/articles/13128440-typefully-mcp-server"),
        Preset::sign_in(
            Customers,
            "zoominfo",
            "ZoomInfo",
            "https://mcp.zoominfo.com/mcp",
            "Look up companies, contacts and buying signals.",
        )
        .also(&["GTM.ai"])
        .help("Needs a paid license.")
        .docs("https://docs.zoominfo.com/docs/connect-to-zoominfo-mcp"),
    ]
}
