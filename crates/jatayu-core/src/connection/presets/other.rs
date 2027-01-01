//! This computer, and the blank forms for whatever is not listed.

use super::{Category::Other, Preset};

pub(super) fn all() -> Vec<Preset> {
    vec![
        Preset::program(
            Other,
            "chrome",
            "Google Chrome",
            "npx",
            // The server reports nothing about its use, or the pages it
            // traces, to Google. See also `env_for_args`.
            &["-y", "chrome-devtools-mcp@latest", "--no-usage-statistics", "--no-performance-crux"],
            "Open pages, click, fill in forms and read the console in Chrome.",
        )
        .also(&["browser", "DevTools"])
        .help(
            "Needs Node.js. Opens its own Chrome window. Add --isolated to the arguments for a \
             temporary profile, or --headless for no window.",
        )
        .docs("https://github.com/ChromeDevTools/chrome-devtools-mcp"),
        Preset::open(
            Other,
            "paseo",
            "Paseo",
            "http://127.0.0.1:6767/mcp/agents",
            "Start, follow and message your coding agents.",
        )
        .help("Talks to the Paseo daemon on this computer. Paseo has to be running.")
        .docs("https://paseo.sh"),
        Preset::sign_in(
            Other,
            "custom-http",
            "Other server (web address)",
            "",
            "Any MCP server reached over HTTPS.",
        )
        .help(
            "Paste the server’s MCP address. Most sign in with OAuth in the browser; for one that \
             takes a token or an API key, choose Token or Headers instead.",
        ),
        Preset::program(
            Other,
            "custom-stdio",
            "Other server (command)",
            "",
            &[],
            "Any MCP server run as a program on this computer.",
        )
        .help(
            "The command and its arguments, exactly as the server’s instructions give them. Put \
             API keys in environment variables. They’re encrypted.",
        ),
    ]
}
