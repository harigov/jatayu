//! Messages, calls, meetings and the calendar.

use super::{Category::Talk, Preset};

pub(super) fn all() -> Vec<Preset> {
    vec![
        Preset::sign_in(
            Talk,
            "slack",
            "Slack",
            "https://mcp.slack.com/mcp",
            "Search and read channels and messages, and send them.",
        )
        .also(&["chat", "channels"])
        .scopes(&[
            "search:read.public",
            "search:read.private",
            "search:read.mpim",
            "search:read.im",
            "search:read.users",
            "channels:history",
            "groups:history",
            "mpim:history",
            "im:history",
            "channels:read",
            "groups:read",
            "mpim:read",
            "users:read",
            "chat:write",
        ])
        .own_app("From your Slack app’s Basic Information page.", Some("From the same page."))
        .help(
            "Slack signs in only through an app of your own. Make one at api.slack.com/apps, turn \
             on Model Context Protocol and PKCE in it (PKCE can’t be turned off again), and add \
             the return address and the permissions below as user scopes. An admin may have to \
             approve it.",
        )
        .docs("https://docs.slack.dev/ai/slack-mcp-server/"),
        Preset::sign_in(
            Talk,
            "gmail",
            "Gmail",
            "https://gmailmcp.googleapis.com/mcp/v1self",
            "Search and read email, write drafts and manage labels.",
        )
        .also(&["Google Mail", "Google Workspace", "email"])
        .scopes(&[
            "https://www.googleapis.com/auth/gmail.readonly",
            "https://www.googleapis.com/auth/gmail.compose",
            "https://www.googleapis.com/auth/gmail.modify",
        ])
        .google("the Gmail API and the Gmail MCP API", ""),
        Preset::sign_in(
            Talk,
            "google-calendar",
            "Google Calendar",
            "https://calendarmcp.googleapis.com/mcp/v1self",
            "Find free time and create, change and answer events.",
        )
        .also(&["gcal", "Google Workspace"])
        .scopes(&[
            "https://www.googleapis.com/auth/calendar.calendarlist.readonly",
            "https://www.googleapis.com/auth/calendar.events.freebusy",
            "https://www.googleapis.com/auth/calendar.events.readonly",
            "https://www.googleapis.com/auth/calendar.events",
        ])
        .google("the Calendar API and the Calendar MCP API", ""),
        Preset::sign_in(
            Talk,
            "zoom",
            "Zoom",
            "https://mcp.zoom.us/mcp/zoom/streamable",
            "Search meetings, read summaries and recordings, and schedule meetings.",
        )
        .also(&["meetings"])
        .own_app(
            "From your app’s credentials in the Zoom App Marketplace.",
            Some("From the same page."),
        )
        .help(
            "Zoom signs in only through an app of your own. In its App Marketplace, build a \
             General app with the return address below and the scopes for meetings. Your account \
             needs the developer role.",
        )
        .docs("https://developers.zoom.us/docs/mcp/servers/connect-to-zoom-mcp-servers/"),
        Preset::sign_in(
            Talk,
            "beeper",
            "Beeper",
            "http://localhost:23373/v0/mcp",
            "Search your chats across networks and send messages.",
        )
        .also(&[
            "WhatsApp",
            "Signal",
            "Telegram",
            "iMessage",
            "Instagram",
            "Messenger",
            "Discord",
            "LinkedIn",
            "Matrix",
        ])
        .help(
            "Needs Beeper Desktop open on this computer, where you approve the connection. Turn on \
             sensitive actions there if Jatayu may send. Beeper reaches WhatsApp and some others \
             unofficially, which can put an account there at risk.",
        )
        .docs("https://developers.beeper.com/desktop-api/mcp"),
        Preset::sign_in(
            Talk,
            "calendly",
            "Calendly",
            "https://mcp.calendly.com",
            "Check availability, manage event types and book or cancel meetings.",
        )
        .docs("https://developer.calendly.com/calendly-mcp-server"),
        Preset::sign_in(
            Talk,
            "granola",
            "Granola",
            "https://mcp.granola.ai/mcp",
            "Search your meeting notes and transcripts.",
        )
        .also(&["meeting notes"])
        .help("A free plan sees the last 30 days, and no transcripts.")
        .docs("https://docs.granola.ai/help-center/sharing/integrations/mcp"),
        Preset::sign_in(
            Talk,
            "webex",
            "Webex",
            "https://mcp.webexapis.com/mcp/webex-suite",
            "Find meetings and transcripts, search messages and send updates.",
        )
        .also(&["Cisco"])
        .own_app(
            "From your integration at developer.webex.com.",
            Some("Shown once, when you make the integration."),
        )
        .help(
            "Your organization’s admin turns on the Webex Suite MCP server in Control Hub first. \
             Then make an integration at developer.webex.com with the return address below and the \
             spark:mcp, meeting and message scopes.",
        )
        .docs("https://developer.webex.com/mcp/docs/webex-suite-mcp-server"),
        Preset::sign_in(
            Talk,
            "google-chat",
            "Google Chat",
            "https://chatmcp.googleapis.com/mcp/v1self",
            "Search conversations, read messages and send replies.",
        )
        .also(&["Google Workspace", "Hangouts"])
        .scopes(&[
            "https://www.googleapis.com/auth/chat.spaces.readonly",
            "https://www.googleapis.com/auth/chat.memberships.readonly",
            "https://www.googleapis.com/auth/chat.messages.readonly",
            "https://www.googleapis.com/auth/chat.messages.create",
            "https://www.googleapis.com/auth/chat.users.readstate",
        ])
        .google(
            "the Chat API and the Chat MCP API",
            "To send, the Chat API’s Configuration page has to be filled in too.",
        ),
        Preset::sign_in(
            Talk,
            "google-contacts",
            "Google Contacts",
            "https://people.googleapis.com/mcp/v1",
            "Look up people in your contacts and company directory.",
        )
        .also(&["People API", "address book"])
        .scopes(&[
            "https://www.googleapis.com/auth/contacts.readonly",
            "https://www.googleapis.com/auth/directory.readonly",
            "https://www.googleapis.com/auth/userinfo.profile",
        ])
        .google("the People API", ""),
        Preset::sign_in(
            Talk,
            "fastmail",
            "Fastmail",
            "https://api.fastmail.com/mcp",
            "Search and send mail and manage calendars and contacts.",
        )
        .also(&["email"])
        .docs("https://www.fastmail.help/hc/en-us/articles/15869557281295"),
        Preset::sign_in(
            Talk,
            "x",
            "X",
            "https://api.x.com/mcp",
            "Search posts, read bookmarks and draft articles.",
        )
        .also(&["Twitter"])
        .scopes(&[
            "tweet.read",
            "tweet.write",
            "users.read",
            "follows.read",
            "like.read",
            "list.read",
            "bookmark.read",
            "bookmark.write",
            "offline.access",
        ])
        .own_app("From your app’s keys in X’s Developer Console.", None)
        .help(
            "X signs in only through an app of your own. In its Developer Console, make an OAuth \
             2.0 app of type Native App with the return address below. X charges for use of its \
             API.",
        )
        .docs("https://docs.x.com/tools/mcp"),
        Preset::sign_in(
            Talk,
            "fireflies",
            "Fireflies",
            "https://api.fireflies.ai/mcp",
            "Search meeting transcripts, summaries and action items.",
        )
        .also(&["Fireflies.ai", "AskFred"])
        .docs("https://docs.fireflies.ai/getting-started/mcp-configuration"),
        Preset::sign_in(
            Talk,
            "otter",
            "Otter",
            "https://mcp.otter.ai/mcp",
            "Search and read your meeting transcripts.",
        )
        .also(&["Otter.ai"])
        .docs("https://help.otter.ai/hc/en-us/articles/35287607569687"),
        Preset::sign_in(
            Talk,
            "agentmail",
            "AgentMail",
            "https://mcp.agentmail.to/mcp",
            "Give Jatayu its own inboxes to send and read email.",
        )
        .docs("https://docs.agentmail.to/integrations/mcp"),
        Preset::sign_in(
            Talk,
            "aircall",
            "Aircall",
            "https://mcp.aircall.io/mcp",
            "Read calls, transcripts, summaries and contacts.",
        )
        .help(
            "It can read but not change anything. You need permission to manage integrations, and \
             transcripts need the AI add-on.",
        )
        .docs("https://developer.aircall.io/docs/connect-to-aircall-mcp-server"),
        Preset::sign_in(
            Talk,
            "avoma",
            "Avoma",
            "https://mcp.avoma.com/mcp",
            "Search meetings, transcripts and call insights.",
        )
        .help("Needs an Organization or Enterprise plan, or the API Access add-on.")
        .docs("https://help.avoma.com/avoma-mcp-server-user-guide"),
        Preset::sign_in(
            Talk,
            "bird",
            "Bird",
            "https://mcp.bird.com",
            "Send and check email, SMS and WhatsApp messages.",
        )
        .also(&["MessageBird"])
        .help("What it sends comes out of your account’s balance.")
        .docs("https://bird.com/docs/ai/mcp-server"),
        Preset::sign_in(
            Talk,
            "cal-com",
            "Cal.com",
            "https://mcp.cal.com/mcp",
            "Manage bookings, event types and availability.",
        )
        .docs("https://cal.com/docs/mcp-server"),
        Preset::sign_in(
            Talk,
            "circleback",
            "Circleback",
            "https://app.circleback.ai/api/mcp",
            "Search meetings, notes, transcripts and action items.",
        )
        .docs("https://circleback.ai/docs/mcp"),
        Preset::sign_in(
            Talk,
            "elevenlabs",
            "ElevenLabs",
            "https://api.elevenlabs.io/v1/mcp",
            "Manage voice agents and make speech, images and video.",
        )
        .places(&[
            ("Global", "https://api.elevenlabs.io/v1/mcp"),
            ("Europe", "https://api.eu.residency.elevenlabs.io/v1/mcp"),
            ("India", "https://api.in.residency.elevenlabs.io/v1/mcp"),
            ("Singapore", "https://api.sg.residency.elevenlabs.io/v1/mcp"),
        ])
        .help("Making audio or video uses your credits.")
        .docs("https://elevenlabs.io/docs/agents-platform/operate/hosted-mcp"),
        Preset::sign_in(
            Talk,
            "fathom",
            "Fathom",
            "https://api.fathom.ai/mcp",
            "Search your recorded meetings, summaries and transcripts.",
        )
        .docs("https://developers.fathom.ai/mcp-docs"),
        Preset::sign_in(
            Talk,
            "front",
            "Front",
            "https://mcp.frontapp.com/mcp",
            "Search shared inbox conversations, draft and send replies.",
        )
        .own_app("From your app’s OAuth page in Front.", Some("From the same page."))
        .help(
            "Front signs in only through an app of your own. In Settings → Company → Developer, \
             make one with the Front MCP feature and the return address below.",
        )
        .docs("https://dev.frontapp.com/docs/mcp-server"),
        Preset::sign_in(
            Talk,
            "grain",
            "Grain",
            "https://api.grain.com/_/mcp",
            "Search meeting recordings, transcripts and notes.",
        )
        .docs("https://developers.grain.com/mcp"),
        Preset::sign_in(
            Talk,
            "krisp",
            "Krisp",
            "https://mcp.krisp.ai/mcp",
            "Search your meeting transcripts and notes.",
        )
        .help("Needs a paid plan.")
        .docs("https://krisp.ai/ai-note-taker/mcp/"),
        Preset::sign_in(
            Talk,
            "missive",
            "Missive",
            "https://mcp.missiveapp.com",
            "Search conversations, check the calendar and draft or send replies.",
        )
        .help(
            "Needs a Productive or Business plan, and an admin to turn on MCP in every \
             organization you belong to.",
        )
        .docs("https://missiveapp.com/docs/ai/mcp/server"),
        Preset::sign_in(
            Talk,
            "quo",
            "Quo",
            "https://mcp.quo.com/mcp",
            "Read calls and texts, send messages and manage contacts.",
        )
        .also(&["OpenPhone"])
        .docs("https://www.quo.com/docs/mcp/overview"),
        Preset::sign_in(
            Talk,
            "read-ai",
            "Read AI",
            "https://api.read.ai/mcp",
            "Find and analyze meeting reports, transcripts and action items.",
        )
        .places(&[
            ("Standard", "https://api.read.ai/mcp"),
            ("Europe", "https://prod-eu-api.read.ai/mcp"),
            ("Canada", "https://prod-ca-api.read.ai/mcp"),
        ])
        .help("In a workspace, downloads have to be on under Reports & Sharing.")
        .docs("https://support.read.ai/hc/en-us/articles/49381158409491"),
        Preset::sign_in(
            Talk,
            "savvycal",
            "SavvyCal",
            "https://savvycal.com/mcp",
            "Check your calendar, find open times and book meetings.",
        )
        .docs("https://developers.savvycal.com/mcp"),
        Preset::sign_in(
            Talk,
            "superhuman-mail",
            "Superhuman Mail",
            "https://mcp.mail.superhuman.com/mcp",
            "Search email, draft replies in your voice and manage events.",
        )
        .also(&["email"])
        .help(
            "Needs a Business plan or higher with Ask AI on, and its Chrome extension in the \
             browser you sign in with.",
        )
        .docs("https://help.superhuman.com/hc/en-us/articles/46005696690317"),
        Preset::sign_in(
            Talk,
            "tactiq",
            "Tactiq",
            "https://mcp.tactiq.io",
            "Search and read your meeting transcripts.",
        )
        .help("Summaries and whole transcripts need a Team plan.")
        .docs("https://help.tactiq.io/en/articles/14883619-tactiq-mcp-server"),
        Preset::sign_in(
            Talk,
            "tldv",
            "tl;dv",
            "https://mcp.tldv.io/mcp",
            "Search meeting recordings, transcripts and notes.",
        )
        .help("Needs a Pro plan or higher.")
        .docs("https://intercom.help/tldv/en/articles/15322415-mcp"),
        Preset::sign_in(
            Talk,
            "vapi",
            "Vapi",
            "https://mcp.vapi.ai/mcp",
            "Manage voice assistants, phone numbers and calls.",
        )
        .help("Works only with accounts in the United States. Calls cost money.")
        .docs("https://docs.vapi.ai/sdk/mcp-server"),
    ]
}
