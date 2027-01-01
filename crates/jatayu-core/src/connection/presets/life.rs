//! Home, health, reading and getting about.

use super::{Category::Life, Preset};

pub(super) fn all() -> Vec<Preset> {
    vec![
        Preset::key(
            Life,
            "home-assistant",
            "Home Assistant",
            "https://{host}/api/mcp",
            "See and control the devices in your home.",
        )
        .also(&["smart home", "Hass"])
        .gap("host", "Home Assistant address", "Where you open it, like home.example.com.")
        .token(
            "Long-lived access token",
            "In Home Assistant: your profile → Security → Long-lived access tokens.",
        )
        .help(
            "Add the Model Context Protocol Server integration in Home Assistant first. Jatayu \
             needs its https address.",
        )
        .docs("https://www.home-assistant.io/integrations/mcp_server/"),
        Preset::open(
            Life,
            "google-maps",
            "Google Maps",
            "https://mapstools.googleapis.com/mcp",
            "Search places, plan routes and check the weather.",
        )
        .also(&["places", "directions"])
        .header(
            "X-Goog-Api-Key",
            "API key",
            "In the Google Cloud console: APIs & Services → Credentials.",
        )
        .help("Turn on the Maps Grounding Lite API in a Google Cloud project for the key.")
        .docs("https://developers.google.com/maps/ai/grounding-lite"),
        Preset::sign_in(
            Life,
            "readwise",
            "Readwise",
            "https://mcp2.readwise.io/mcp",
            "Search your highlights and saved articles, and tidy your Reader inbox.",
        )
        .also(&["Reader", "highlights"])
        .help("Needs a Readwise subscription.")
        .docs("https://docs.readwise.io/tools/mcp"),
        Preset::sign_in(
            Life,
            "withings",
            "Withings",
            "https://mcp.withings.com/mcp",
            "Read weight, sleep, activity and blood pressure, and log readings.",
        )
        .also(&["scale", "ScanWatch"])
        .help("Needs Withings+.")
        .docs("https://static.withings.com/content/v2/app/mcp/en/index.html"),
        Preset::open(
            Life,
            "alltrails",
            "AllTrails",
            "https://www.alltrails.com/mcp",
            "Find trails and check their details and weather.",
        )
        .also(&["hiking"])
        .docs(
            "https://support.alltrails.com/hc/en-us/articles/47343827423764-AllTrails-integrations-with-AI-services",
        ),
        Preset::sign_in(
            Life,
            "raindrop",
            "Raindrop.io",
            "https://api.raindrop.io/rest/v2/ai/mcp",
            "Find, add and organize your bookmarks.",
        )
        .also(&["bookmarks"])
        .help("Searching inside saved pages needs Pro.")
        .docs("https://help.raindrop.io/integrations/mcp"),
        Preset::open(Life, "kiwi", "Kiwi.com", "https://mcp.kiwi.com", "Search for flights.")
            .also(&["flights"])
            .docs("https://www.kiwi.com/ag/pages/mcp/"),
        Preset::sign_in(
            Life,
            "luma",
            "Luma",
            "https://mcp.luma.com",
            "Find events and manage the ones you host.",
        )
        .also(&["events"])
        .docs("https://help.luma.com/p/mcp"),
        Preset::open(
            Life,
            "wikidata",
            "Wikidata",
            "https://wd-mcp.wmcloud.org/mcp/",
            "Look up facts about people, places and things.",
        )
        .also(&["Wikipedia"])
        .docs("https://www.wikidata.org/wiki/Wikidata:MCP"),
        Preset::sign_in(
            Life,
            "consensus",
            "Consensus",
            "https://mcp.consensus.app/mcp",
            "Search scientific papers and summarize the evidence.",
        )
        .also(&["research papers"])
        .help("A free account works, within lower limits.")
        .docs("https://docs.consensus.app/docs/mcp"),
        Preset::sign_in(
            Life,
            "coros",
            "COROS",
            "https://mcp.coros.com/mcp",
            "Ask about your runs, rides, sleep and training load.",
        )
        .also(&["running watch"])
        .docs("https://support.coros.com/hc/en-us/articles/50841795180948"),
        Preset::sign_in(
            Life,
            "mapbox",
            "Mapbox",
            "https://mcp.mapbox.com/mcp",
            "Search places, get directions and make map images.",
        )
        .also(&["maps"])
        .docs("https://docs.mapbox.com/api/guides/mcp-server/"),
        Preset::sign_in(
            Life,
            "scite",
            "Scite",
            "https://api.scite.ai/mcp",
            "Search research papers and see how others cite them.",
        )
        .also(&["citations"])
        .help("Needs a paid plan or a trial.")
        .docs("https://scite.ai/mcp"),
        Preset::sign_in(
            Life,
            "tomtom",
            "TomTom",
            "https://mcp.tomtom.com/maps",
            "Search places, plan routes and check traffic.",
        )
        .also(&["maps", "traffic"])
        .help("Every account comes with a free key.")
        .docs("https://docs.tomtom.com/tomtom-mcp/documentation/quick-setup"),
        Preset::open(
            Life,
            "trivago",
            "trivago",
            "https://mcp.trivago.com/mcp",
            "Search hotels and compare prices.",
        )
        .also(&["hotels"])
        .docs("https://mcp.trivago.com/docs"),
    ]
}
