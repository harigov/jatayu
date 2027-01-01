//! Projects, documents, files.

use super::{Category::Work, Preset};

pub(super) fn all() -> Vec<Preset> {
    vec![
        Preset::sign_in(
            Work,
            "notion",
            "Notion",
            "https://mcp.notion.com/mcp",
            "Search, read, create and update pages and databases.",
        )
        .also(&["wiki"])
        .help("A workspace admin may have to approve it.")
        .docs("https://developers.notion.com/guides/mcp/get-started-with-mcp"),
        Preset::sign_in(
            Work,
            "atlassian",
            "Atlassian",
            "https://mcp.atlassian.com/v2/mcp",
            "Find and update Jira issues, Confluence pages and Compass.",
        )
        .also(&[
            "Jira",
            "Confluence",
            "Bitbucket",
            "Compass",
            "Loom",
            "Rovo",
            "Jira Service Management",
            "Opsgenie",
        ])
        .help("One sign-in for all of them. Your site’s admin decides which apps may connect.")
        .docs(
            "https://support.atlassian.com/security-and-access-policies/docs/available-atlassian-mcp-server-domains/",
        ),
        Preset::sign_in(
            Work,
            "linear",
            "Linear",
            "https://mcp.linear.app/mcp",
            "Find, create and update issues, projects and comments.",
        )
        .also(&["issues", "tickets"])
        .help("Each connection is one workspace.")
        .docs("https://linear.app/docs/mcp"),
        Preset::sign_in(
            Work,
            "asana",
            "Asana",
            "https://mcp.asana.com/v2/mcp",
            "Find, create and update tasks and projects.",
        )
        .own_app("From your app in Asana’s developer console.", Some("From the same page."))
        .help(
            "Asana signs in only through an app of your own. In its developer console, make an app \
             of type “MCP app” with the return address below.",
        )
        .docs("https://developers.asana.com/docs/integrating-with-asanas-mcp-server"),
        Preset::sign_in(
            Work,
            "google-drive",
            "Google Drive",
            "https://drivemcp.googleapis.com/mcp/v1self",
            "Find, read and create files in Drive.",
        )
        .also(&["GDrive", "Google Workspace"])
        .scopes(&[
            "https://www.googleapis.com/auth/drive.readonly",
            "https://www.googleapis.com/auth/drive.file",
        ])
        .google("the Drive API and the Drive MCP API", ""),
        Preset::sign_in(
            Work,
            "google-docs",
            "Google Docs",
            "https://docsmcp.googleapis.com/mcp/v1self",
            "Read and edit your Google Docs.",
        )
        .also(&["Google Workspace"])
        .scopes(&[
            "https://www.googleapis.com/auth/drive.readonly",
            "https://www.googleapis.com/auth/drive.file",
            "https://www.googleapis.com/auth/documents.readonly",
            "https://www.googleapis.com/auth/documents",
        ])
        .google("the Docs API and the Docs MCP API", ""),
        Preset::sign_in(
            Work,
            "google-sheets",
            "Google Sheets",
            "https://sheetsmcp.googleapis.com/mcp/v1self",
            "Read and edit your spreadsheets.",
        )
        .also(&["spreadsheets", "Google Workspace"])
        .scopes(&[
            "https://www.googleapis.com/auth/drive.readonly",
            "https://www.googleapis.com/auth/drive.file",
            "https://www.googleapis.com/auth/spreadsheets.readonly",
            "https://www.googleapis.com/auth/spreadsheets",
        ])
        .google("the Sheets API and the Sheets MCP API", ""),
        Preset::sign_in(
            Work,
            "trello",
            "Trello",
            "https://mcp.trello.com/v1",
            "Read and update boards, lists and cards.",
        )
        .also(&["boards", "cards"])
        .help("Each connection is one workspace.")
        .docs("https://github.com/atlassian/trello-mcp-server"),
        Preset::key(
            Work,
            "monday",
            "monday.com",
            "https://mcp.monday.com/mcp",
            "Read and update boards, items and dashboards.",
        )
        .also(&["monday work management"])
        .token(
            "Personal API token",
            "In monday.com: your profile picture → Developers → My access tokens.",
        )
        .help("The token can do whatever your account can.")
        .docs("https://developer.monday.com/api-reference/docs/mcp-api-token"),
        Preset::sign_in(
            Work,
            "todoist",
            "Todoist",
            "https://ai.todoist.net/mcp",
            "Add, find and complete tasks and projects.",
        )
        .docs("https://developer.todoist.com/api/v1/"),
        Preset::sign_in(
            Work,
            "airtable",
            "Airtable",
            "https://mcp.airtable.com/mcp",
            "Search, create and update records and bases.",
        )
        .also(&["bases", "spreadsheet database"])
        .help("An organization admin may have to allow it.")
        .docs("https://support.airtable.com/docs/using-the-airtable-mcp-server"),
        Preset::sign_in(
            Work,
            "miro",
            "Miro",
            "https://mcp.miro.com/",
            "Read and add to your boards.",
        )
        .also(&["whiteboard"])
        .help("On an Enterprise plan, an admin has to turn it on first.")
        .docs("https://developers.miro.com/docs/miro-mcp"),
        Preset::sign_in(
            Work,
            "canva",
            "Canva",
            "https://api.canva.com/connect/v1/mcp",
            "Create, find, edit and export your designs.",
        )
        .also(&["design", "presentations"])
        .own_app("From your app in Canva’s Developer Portal.", Some("From the same page."))
        .help(
            "Canva signs in only through an app of your own. In its Developer Portal, make one, \
             turn on Canva MCP and add the return address below.",
        )
        .docs("https://www.canva.dev/blog/developers/canva-mcp-ga/"),
        Preset::open(
            Work,
            "figma-desktop",
            "Figma (desktop app)",
            "http://127.0.0.1:3845/mcp",
            "Read designs from the Figma app open on this computer.",
        )
        .also(&["Dev Mode", "design"])
        .help(
            "Needs the Figma app open, with its desktop MCP server turned on in Dev Mode, and a \
             Dev or Full seat on a paid plan.",
        )
        .docs("https://developers.figma.com/docs/figma-mcp-server/local-server-installation/"),
        Preset::sign_in(
            Work,
            "box",
            "Box",
            "https://mcp.box.com",
            "Search, read and manage files in Box.",
        )
        .also(&["file storage"])
        .own_app("From the credentials your Box admin made.", Some("From the same place."))
        .help(
            "A Box admin turns on the Box MCP server in the Admin Console, and adds credentials \
             there with the return address below.",
        )
        .docs("https://developer.box.com/guides/box-mcp/remote"),
        Preset::sign_in(
            Work,
            "basecamp",
            "Basecamp",
            "https://mcp.basecamp.com/mcp",
            "Manage projects, to-dos, messages and cards.",
        )
        .also(&["37signals"])
        .docs("https://basecamp.com/mcp"),
        Preset::sign_in(
            Work,
            "google-slides",
            "Google Slides",
            "https://slidesmcp.googleapis.com/mcp/v1self",
            "Read and edit your presentations.",
        )
        .also(&["presentations", "Google Workspace"])
        .scopes(&[
            "https://www.googleapis.com/auth/drive.readonly",
            "https://www.googleapis.com/auth/drive.file",
            "https://www.googleapis.com/auth/presentations.readonly",
            "https://www.googleapis.com/auth/presentations",
        ])
        .google("the Slides API and the Slides MCP API", ""),
        Preset::sign_in(
            Work,
            "google-tasks",
            "Google Tasks",
            "https://tasksmcp.googleapis.com/mcp/v1self",
            "Add, update and complete your Google tasks.",
        )
        .also(&["Google Workspace", "to-do"])
        .scopes(&[
            "https://www.googleapis.com/auth/tasks.readonly",
            "https://www.googleapis.com/auth/tasks",
        ])
        .google("the Tasks MCP API", ""),
        Preset::sign_in(
            Work,
            "typeform",
            "Typeform",
            "https://api.typeform.com/mcp",
            "Create forms and read responses.",
        )
        .also(&["forms", "surveys"])
        .places(&[
            ("Global", "https://api.typeform.com/mcp"),
            ("Europe", "https://api.eu.typeform.com/mcp"),
        ])
        .docs("https://help.typeform.com/hc/en-us/articles/50533862636308"),
        Preset::sign_in(
            Work,
            "aha",
            "Aha!",
            "https://{account}.aha.io/api/v1/mcp",
            "Read and update product ideas, features and roadmaps.",
        )
        .also(&["Aha! Roadmaps", "product roadmap"])
        .gap("account", "Aha! address", "Where you open Aha!, like acme.aha.io.")
        .docs("https://www.aha.io/support/roadmaps/integrations/mcp-server/remote-mcp-server"),
        Preset::sign_in(
            Work,
            "anydo",
            "Any.do",
            "https://mcp.any.do/mcp",
            "Manage tasks, lists, reminders and events.",
        )
        .also(&["to-do", "reminders"])
        .docs("https://www.any.do/developers"),
        Preset::sign_in(
            Work,
            "ashby",
            "Ashby",
            "https://mcp.ashbyhq.com/mcp/v1",
            "Search candidates, jobs, interviews and applications.",
        )
        .docs("https://docs.ashbyhq.com/mcp"),
        Preset::sign_in(
            Work,
            "capacities",
            "Capacities",
            "https://api.capacities.io/mcp",
            "Search, read and create notes in one space.",
        )
        .also(&["notes"])
        .help("You choose a space when you sign in.")
        .docs("https://docs.capacities.io/developer/model-context-protocol"),
        Preset::key(
            Work,
            "coda",
            "Coda (Superhuman Docs)",
            "https://docs.superhuman.com/apis/mcp",
            "Read, write and organize docs and tables.",
        )
        .token("API token", "In your account’s API settings there: Generate API token.")
        .help("Coda is now Superhuman Docs. The token has to be made with its MCP option on.")
        .docs(
            "https://help.superhuman.com/hc/en-us/articles/46210076980365-Connect-to-the-Coda-MCP",
        ),
        Preset::sign_in(
            Work,
            "contentful",
            "Contentful",
            "https://mcp.contentful.com/mcp",
            "Find and edit content in your Contentful spaces.",
        )
        .also(&["cms"])
        .places(&[
            ("Standard", "https://mcp.contentful.com/mcp"),
            ("Europe", "https://mcp.eu.contentful.com/mcp"),
        ])
        .help("Install the Contentful MCP app in each space you want it to reach.")
        .docs("https://contentful.com/developers/docs/tools/mcp-server/"),
        Preset::sign_in(
            Work,
            "craft",
            "Craft",
            "https://mcp.craft.do/my/mcp",
            "Search, write and organize documents and tasks.",
        )
        .also(&["Craft Docs", "notes"])
        .help("You choose a space when you sign in.")
        .docs("https://www.craft.do/imagine/guide/mcp"),
        Preset::sign_in(
            Work,
            "descript",
            "Descript",
            "https://api.descript.com/v2/mcp",
            "Import, transcribe and edit audio and video projects.",
        )
        .also(&["video editing", "podcast", "transcripts"])
        .help("Each connection is one Drive.")
        .docs("https://help.descript.com/developers/mcp/overview"),
        Preset::sign_in(
            Work,
            "egnyte",
            "Egnyte",
            "https://mcp-server.egnyte.com/mcp",
            "Search, read and upload files in Egnyte.",
        )
        .help("Your admin may have to allow it.")
        .docs("https://developers.egnyte.com/integration/cfs/api-docs/remote-mcp-server"),
        Preset::sign_in(
            Work,
            "evernote",
            "Evernote",
            "https://mcp.evernote.com/mcp",
            "Search, read and create notes.",
        )
        .also(&["notes"])
        .help("Needs a paid plan after the 30-day trial.")
        .docs(
            "https://help.evernote.com/hc/en-us/articles/51596325640339-Evernote-MCP-Model-Context-Protocol",
        ),
        Preset::sign_in(
            Work,
            "framer",
            "Framer",
            "https://mcp.framer.com/mcp",
            "Edit your Framer site’s pages and CMS content.",
        )
        .docs("https://www.framer.com/developers/mcp"),
        Preset::sign_in(
            Work,
            "gitbook",
            "GitBook",
            "https://mcp.gitbook.com/mcp",
            "Read and edit your docs and open change requests.",
        )
        .also(&["docs"])
        .docs("https://gitbook.com/docs/developers/gitbook-mcp"),
        Preset::sign_in(
            Work,
            "glean",
            "Glean",
            "https://{instance}-be.glean.com/mcp/default",
            "Search your company’s knowledge through Glean.",
        )
        .also(&["enterprise search"])
        .gap(
            "instance",
            "Glean instance",
            "The part before -be.glean.com in your company’s server address. Your admin has it.",
        )
        .help("A Glean admin decides which apps may connect.")
        .docs("https://developers.glean.com/guides/mcp/"),
        Preset::sign_in(
            Work,
            "guru",
            "Guru",
            "https://mcp.api.getguru.com/mcp",
            "Ask and search your company’s Guru knowledge.",
        )
        .also(&["knowledge base"])
        .help("Needs a team account.")
        .docs("https://developer.getguru.com/docs/guru-mcp-server-overview"),
        Preset::sign_in(
            Work,
            "harvest",
            "Harvest",
            "https://api.harvestapp.com/mcp",
            "Start timers, log hours and check project budgets.",
        )
        .also(&["time tracking", "timesheets"])
        .docs("https://support.getharvest.com/hc/en-us/articles/46293697226381-Harvest-MCP"),
        Preset::sign_in(
            Work,
            "jotform",
            "Jotform",
            "https://mcp.jotform.com",
            "Build forms and read their submissions.",
        )
        .also(&["forms"])
        .docs("https://www.jotform.com/developers/mcp/"),
        Preset::sign_in(
            Work,
            "lucid",
            "Lucid",
            "https://mcp.lucid.app/mcp",
            "Search, summarize and create diagrams and boards.",
        )
        .also(&["Lucidchart", "Lucidspark", "diagrams"])
        .help("On a Team or Enterprise plan, an admin has to turn it on first.")
        .docs("https://help.lucid.co/hc/en-us/articles/42578801807508"),
        Preset::sign_in(
            Work,
            "mintlify",
            "Mintlify",
            "https://mcp.mintlify.com",
            "Edit your docs site and open pull requests.",
        )
        .also(&["docs"])
        .docs("https://www.mintlify.com/docs/ai/mintlify-mcp"),
        Preset::sign_in(
            Work,
            "nuclino",
            "Nuclino",
            "https://api.nuclino.com/mcp",
            "Search, write and organize your team’s wiki.",
        )
        .also(&["wiki"])
        .docs("https://help.nuclino.com/70af7f4f-connect-nuclino-to-ai-assistants-with-mcp"),
        Preset::sign_in(
            Work,
            "pandadoc",
            "PandaDoc",
            "https://mcp.pandadoc.com/v1/mcp",
            "Create, send and track documents for signature.",
        )
        .also(&["e-signature", "proposals"])
        .places(&[
            ("Global", "https://mcp.pandadoc.com/v1/mcp"),
            ("Europe", "https://mcp.pandadoc.eu/v1/mcp"),
        ])
        .docs("https://developers.pandadoc.com/docs/mcp-authentication-and-permissions"),
        Preset::key(
            Work,
            "plane",
            "Plane",
            "https://mcp.plane.so/http/api-key/mcp",
            "Manage work items, cycles and projects.",
        )
        .also(&["Plane.so", "issues"])
        .token("Personal access token", "In your Plane account’s settings.")
        .header(
            "x-workspace-slug",
            "Workspace",
            "The name in your Plane address: acme, for app.plane.so/acme.",
        )
        .plain()
        .docs("https://developers.plane.so/dev-tools/mcp-server"),
        Preset::sign_in(
            Work,
            "productboard",
            "Productboard",
            "https://mcp.productboard.com",
            "Search and update features, feedback and roadmaps.",
        )
        .help("A workspace admin turns on MCP first, in Settings → Integrations.")
        .docs("https://productboard.com/integrations/mcp-server"),
        Preset::key(
            Work,
            "readme",
            "ReadMe",
            "https://docs.readme.com/mcp",
            "Read and edit your ReadMe documentation project.",
        )
        .also(&["API docs"])
        .token("Project API key", "In your ReadMe project: Settings → API Keys.")
        .help("Each key is for one project.")
        .docs("https://docs.readme.com/main/docs/readmes-mcp-server"),
        Preset::sign_in(
            Work,
            "reclaim",
            "Reclaim.ai",
            "https://mcp.reclaim.ai",
            "Plan tasks, habits and focus time on your calendar.",
        )
        .also(&["calendar planning"])
        .help("Reclaim needs a Google or Outlook calendar connected to it.")
        .docs("https://help.reclaim.ai/en/articles/15265289-reclaim-2-0-claude-integration"),
        Preset::sign_in(
            Work,
            "sanity",
            "Sanity",
            "https://mcp.sanity.io",
            "Read and edit content in your Sanity projects.",
        )
        .also(&["cms"])
        .docs("https://www.sanity.io/docs/ai/mcp-server"),
        Preset::sign_in(
            Work,
            "shortcut",
            "Shortcut",
            "https://mcp.shortcut.com/mcp",
            "Find and update stories, epics and iterations.",
        )
        .also(&["Clubhouse"])
        .docs("https://www.shortcut.com/help/integrations/mcp-server"),
        Preset::sign_in(
            Work,
            "slite",
            "Slite",
            "https://api.slite.com/mcp",
            "Search, read and write your team’s docs.",
        )
        .also(&["knowledge base"])
        .docs("https://slite.com/help/lmeen-YwXupV23/Slite-MCP"),
        Preset::key(
            Work,
            "smartsheet",
            "Smartsheet",
            "https://mcp.smartsheet.com",
            "Read and update sheets, rows and projects.",
        )
        .places(&[
            ("United States", "https://mcp.smartsheet.com"),
            ("Europe", "https://mcp.smartsheet.eu"),
            ("Australia", "https://mcp.smartsheet.au"),
        ])
        .token("API access token", "In Smartsheet: Personal Settings → API Access.")
        .help("Needs a Business, Enterprise or Advanced Work Management plan.")
        .docs(
            "https://developers.smartsheet.com/ai-mcp/smartsheet/install-the-smartsheet-mcp-server",
        ),
        Preset::sign_in(
            Work,
            "superlist",
            "Superlist",
            "https://app.superlist.com/mcp",
            "Read, add and update tasks and lists.",
        )
        .also(&["to-do"])
        .docs("https://help.superlist.com/en/articles/658028-superlist-mcp-server"),
        Preset::sign_in(
            Work,
            "tally",
            "Tally",
            "https://api.tally.so/mcp",
            "Build forms and read submissions.",
        )
        .also(&["forms"])
        .docs("https://developers.tally.so/api-reference/mcp"),
        Preset::sign_in(
            Work,
            "things-cloud",
            "Things Cloud",
            "https://api.culturedcode.com/mcp-beta",
            "Add new to-dos to Things from any device.",
        )
        .also(&["Things 3", "Cultured Code"])
        .help(
            "Needs Things 3.26 or later on all your devices. It can add to-dos but not read them.",
        )
        .docs("https://culturedcode.com/things/support/articles/8842121/"),
        Preset::key(
            Work,
            "ticktick",
            "TickTick",
            "https://mcp.ticktick.com",
            "Add, find and complete tasks and lists.",
        )
        .also(&["Dida365", "to-do"])
        .places(&[
            ("TickTick", "https://mcp.ticktick.com"),
            ("Dida365 (China)", "https://mcp.dida365.com"),
        ])
        .token("API token", "In TickTick on the web: Settings → Account & Security → API Token.")
        .docs("https://help.ticktick.com/articles/7438129581631995904"),
        Preset::sign_in(
            Work,
            "toggl",
            "Toggl",
            "https://app.toggl.com/mcp",
            "Track time and manage tasks, projects and reports.",
        )
        .also(&["Toggl Track", "time tracking"])
        .places(&[
            ("United States", "https://app.toggl.com/mcp"),
            ("Europe", "https://app.eu.toggl.com/mcp"),
        ])
        .help("An organization admin can turn this off.")
        .docs("https://docs.toggl.com/toggl-mcp-and-cl"),
        Preset::sign_in(
            Work,
            "webflow",
            "Webflow",
            "https://mcp.webflow.com/mcp",
            "Edit your sites, pages and CMS content.",
        )
        .places(&[
            ("Global", "https://mcp.webflow.com/mcp"),
            ("Europe", "https://mcp.eu.webflow.com/mcp"),
        ])
        .help("You choose which sites it may reach when you sign in.")
        .docs("https://developers.webflow.com/mcp/reference/getting-started"),
        Preset::sign_in(
            Work,
            "whimsical",
            "Whimsical",
            "https://mcp.whimsical.com/mcp",
            "Create and read boards, diagrams and docs.",
        )
        .also(&["flowcharts", "mind maps", "whiteboard"])
        .help("Your plan’s limits apply.")
        .docs("https://whimsical.com/mcp"),
        Preset::sign_in(
            Work,
            "wix",
            "Wix",
            "https://mcp.wix.com/mcp",
            "Manage your Wix sites, content and business tools.",
        )
        .docs("https://dev.wix.com/docs/api-reference/articles/wix-mcp/about-the-wix-mcp"),
        Preset::sign_in(
            Work,
            "wordpress-com",
            "WordPress.com",
            "https://public-api.wordpress.com/wpcom/v2/mcp/v1",
            "Manage posts, pages and site settings.",
        )
        .also(&["Jetpack", "blog"])
        .help("Some tools depend on your site’s plan.")
        .docs("https://developer.wordpress.com/docs/mcp/"),
        Preset::key(
            Work,
            "wrike",
            "Wrike",
            "https://mcp.wrike.com/v2",
            "Find and update tasks, folders and projects.",
        )
        .token(
            "Permanent access token",
            "In Wrike: your profile → Apps & Integrations → API, in an app you make there.",
        )
        .help("The token can do whatever your account can.")
        .docs("https://developers.wrike.com/docs/mcp-legacy-authentication-pat"),
    ]
}
