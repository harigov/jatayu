//! Payments, books, banks and markets.

use super::{Category::Money, Preset};

pub(super) fn all() -> Vec<Preset> {
    vec![
        Preset::sign_in(
            Money,
            "stripe",
            "Stripe",
            "https://mcp.stripe.com",
            "Look up and manage payments, customers, invoices and subscriptions.",
        )
        .docs("https://docs.stripe.com/mcp"),
        Preset::sign_in(
            Money,
            "paypal",
            "PayPal",
            "https://mcp.paypal.com/mcp",
            "Create invoices and look up orders, transactions and disputes.",
        )
        .docs("https://developer.paypal.com/ai-tools/mcp-server"),
        Preset::program(
            Money,
            "square",
            "Square",
            "npx",
            &["-y", "square-mcp-server", "start"],
            "Work with payments, orders, catalog, customers and inventory.",
        )
        .env("ACCESS_TOKEN", "Access token", "In your application’s Credentials.")
        .env("SANDBOX", "Sandbox (optional)", "Type “true” for a sandbox token.")
        .optional()
        .plain()
        .help("Needs Node.js. Make an application in the Square Developer Console for the token.")
        .docs("https://developer.squareup.com/docs/mcp"),
        Preset::sign_in(
            Money,
            "ynab",
            "YNAB",
            "https://api.ynab.com/mcp",
            "Check your budget, spending and balances, and update transactions.",
        )
        .also(&["You Need A Budget", "budget"])
        .help("You choose whether it may make changes when you sign in.")
        .docs("https://support.ynab.com/en_us/mcp-S1wvNaXAMe"),
        Preset::sign_in(
            Money,
            "monarch",
            "Monarch",
            "https://api.monarch.com/mcp",
            "Ask about spending, net worth and budgets.",
        )
        .also(&["Monarch Money"])
        .help("Available in the United States and Canada.")
        .docs("https://help.monarch.com/hc/en-us/articles/50207234679956-Monarch-MCP-Connector"),
        Preset::sign_in(
            Money,
            "brex",
            "Brex",
            "https://api.brex.com/mcp",
            "Look up company cards, expenses, accounts and transactions.",
        )
        .docs("https://developer.brex.com/docs/mcp"),
        Preset::sign_in(
            Money,
            "mercury",
            "Mercury",
            "https://mcp.mercury.com/mcp",
            "Check balances, transactions and account details.",
        )
        .docs("https://docs.mercury.com/docs/connecting-mercury-mcp"),
        Preset::program(
            Money,
            "xero",
            "Xero",
            "npx",
            &["-y", "@xeroapi/xero-mcp-server@latest"],
            "Work with invoices, contacts and accounts in your books.",
        )
        .env("XERO_CLIENT_ID", "Client ID", "From your custom connection, under My Apps.")
        .plain()
        .env("XERO_CLIENT_SECRET", "Client secret", "From the same page.")
        .help(
            "Needs Node.js, and a custom connection made at developer.xero.com, which Xero charges \
             for.",
        )
        .docs("https://developer.xero.com/documentation/guides/oauth2/custom-connections"),
        Preset::sign_in(
            Money,
            "robinhood",
            "Robinhood",
            "https://agent.robinhood.com/mcp/trading",
            "Review a dedicated trading account and place trades.",
        )
        .help(
            "You open a separate account for Jatayu when you sign in. Trades there use real money. \
             In the United States only.",
        )
        .docs("https://robinhood.com/us/en/support/articles/onboarding-an-external-agent/"),
        Preset::sign_in(
            Money,
            "gusto",
            "Gusto",
            "https://mcp.api.gusto.com",
            "Look up payroll, employees and company details.",
        )
        .help("You need to be an admin there.")
        .docs("https://gusto.com/product/integrations/gusto-mcp"),
        Preset::program(
            Money,
            "alpaca",
            "Alpaca",
            "uvx",
            &["alpaca-mcp-server"],
            "Check your portfolio and market data and place trades.",
        )
        .env("ALPACA_API_KEY", "API key", "On your Alpaca dashboard.")
        .env("ALPACA_SECRET_KEY", "Secret key", "Shown once, when you make the key.")
        .env(
            "ALPACA_PAPER_TRADE",
            "Paper trading (optional)",
            "Type “false” to trade with real money.",
        )
        .optional()
        .plain()
        .help("Needs uv. It trades on paper until you say otherwise.")
        .docs("https://docs.alpaca.markets/us/docs/alpaca-mcp-server"),
        Preset::sign_in(
            Money,
            "alpha-vantage",
            "Alpha Vantage",
            "https://mcp.alphavantage.co/mcp",
            "Get stock, currency, crypto and economic data.",
        )
        .help("A free key has low daily limits.")
        .docs("https://mcp.alphavantage.co/"),
        Preset::sign_in(
            Money,
            "bigcommerce",
            "BigCommerce",
            "https://api.bigcommerce.com/mcp",
            "Update products, prices and stock, run promotions and handle orders.",
        )
        .help("The store’s owner turns on Store Management MCP first, in Settings → API.")
        .docs("https://docs.bigcommerce.com/developer/api-reference/mcp/store-management"),
        Preset::sign_in(
            Money,
            "carta",
            "Carta",
            "https://mcp.app.carta.com/mcp",
            "Ask about cap tables, equity and fund data.",
        )
        .help("Some fund tools need data sharing turned on."),
        Preset::key(
            Money,
            "chargebee",
            "Chargebee",
            "https://{site}.mcp.chargebee.com/data_lookup_agent",
            "Look up subscriptions, customers, invoices and payments.",
        )
        .places(&[
            ("United States", "https://{site}.mcp.chargebee.com/data_lookup_agent"),
            ("Europe", "https://{site}.mcp.eu.chargebee.com/data_lookup_agent"),
            ("Australia", "https://{site}.mcp.au.chargebee.com/data_lookup_agent"),
        ])
        .gap(
            "site",
            "Chargebee site",
            "The first part of your address there: acme, for acme.chargebee.com.",
        )
        .token("MCP API key", "In the same place.")
        .help("Turn on MCP access first, in Settings → Configure Chargebee → Agentic AI.")
        .docs("https://www.chargebee.com/docs/billing/2.0/ai-in-chargebee/data-lookup-agent"),
        Preset::open(
            Money,
            "coingecko",
            "CoinGecko",
            "https://mcp.api.coingecko.com/mcp",
            "Get crypto prices, market data and trends.",
        )
        .help("Works without an account, within shared limits.")
        .docs("https://docs.coingecko.com/ai-integration/mcp-server"),
        Preset::key(
            Money,
            "deel",
            "Deel",
            "https://api.letsdeel.com/mcp",
            "Look up workers, contracts, time off and payments.",
        )
        .token("Personal access token", "In Deel: More → Developer → Apps.")
        .help("Your organization’s verification has to be complete.")
        .docs("https://developer.deel.com/mcp/authorization"),
        Preset::sign_in(
            Money,
            "expensify",
            "Expensify",
            "https://www.expensify.com/mcp/",
            "Read your expenses, reports and policies.",
        )
        .help("It can read but not change anything.")
        .docs(
            "https://help.expensify.com/articles/new-expensify/connections/ai-and-developers/Use-the-Expensify-MCP-Server-With-AI-Assistants",
        ),
        Preset::sign_in(
            Money,
            "gocardless",
            "GoCardless",
            "https://mcp.gocardless.com",
            "Look up bank debit payments, mandates, customers and payouts.",
        )
        .help("You choose live or sandbox when you sign in.")
        .docs("https://docs.gocardless.com/docs/developer-resources/mcp"),
        Preset::sign_in(
            Money,
            "interactive-brokers",
            "Interactive Brokers",
            "https://api.ibkr.com/v1/api/mcp-public",
            "Analyze your portfolio and prepare trades for you to approve.",
        )
        .also(&["IBKR"])
        .help("Not available in India or Japan.")
        .docs("https://www.interactivebrokers.com/en/trading/ai-integrations.php"),
        Preset::sign_in(
            Money,
            "mollie",
            "Mollie",
            "https://mcp.mollie.com/mcp",
            "Look up payments, refunds, settlements and payment links.",
        )
        .docs("https://docs.mollie.com/docs/mollie-mcp-server"),
        Preset::sign_in(
            Money,
            "morningstar",
            "Morningstar",
            "https://mcp.morningstar.com/mcp",
            "Research funds and stocks with Morningstar data.",
        )
        .help("Needs a licensed subscription."),
        Preset::key(
            Money,
            "paddle",
            "Paddle",
            "https://mcp.paddle.com/mcp",
            "Manage products, prices, subscriptions and transactions.",
        )
        .places(&[
            ("Live", "https://mcp.paddle.com/mcp"),
            ("Sandbox", "https://sandbox-mcp.paddle.com/mcp"),
        ])
        .token("API key", "In Paddle: Developer tools → Authentication.")
        .help("The sandbox needs a key of its own.")
        .docs("https://developer.paddle.com/sdks/ai/paddle-mcp"),
        Preset::sign_in(
            Money,
            "pleo",
            "Pleo",
            "https://mcp.pleo.io/mcp",
            "Look up company spending, expenses and receipts.",
        )
        .help("MCP access has to be on for your company.")
        .docs("https://developers.pleo.io/docs/current/pleo-mcp/how-tos/installation/custom-mcp"),
        Preset::sign_in(
            Money,
            "polar",
            "Polar",
            "https://mcp.polar.sh/mcp/polar-mcp",
            "Manage products, customers, orders and subscriptions.",
        )
        .places(&[
            ("Live", "https://mcp.polar.sh/mcp/polar-mcp"),
            ("Sandbox", "https://mcp.polar.sh/mcp/polar-sandbox"),
        ])
        .docs("https://polar.sh/docs/integrate/mcp"),
        Preset::sign_in(
            Money,
            "public",
            "Public",
            "https://mcp.public.com/mcp",
            "Review your portfolio and place trades.",
        )
        .also(&["Public.com"])
        .help("Trades use real money.")
        .docs("https://public.com/api/docs/templates/hosted-mcp"),
        Preset::sign_in(
            Money,
            "qonto",
            "Qonto",
            "https://mcp.qonto.com/mcp",
            "Check balances, transactions and invoices.",
        )
        .help("Managers and employees need an admin to turn it on.")
        .docs("https://docs.qonto.com/mcp/overview"),
        Preset::sign_in(
            Money,
            "razorpay",
            "Razorpay",
            "https://mcp.razorpay.com/mcp",
            "Create payment links and look up payments, orders and refunds.",
        )
        .help("Works only in live mode, with real payments.")
        .docs("https://razorpay.com/docs/mcp-server/"),
        Preset::sign_in(
            Money,
            "remote",
            "Remote",
            "https://mcp.remote.com/mcp",
            "Look up employees, time off, payroll and expenses.",
        )
        .docs("https://developer.remote.com/docs/quick-start-guide-2"),
        Preset::key(
            Money,
            "revenuecat",
            "RevenueCat",
            "https://mcp.revenuecat.ai/mcp",
            "Manage apps, products, entitlements and offerings, and read metrics.",
        )
        .token("API v2 secret key", "In your RevenueCat project, under API keys.")
        .docs("https://www.revenuecat.com/docs/tools/mcp/setup"),
        Preset::program(
            Money,
            "woocommerce",
            "WooCommerce",
            "npx",
            &["-y", "@automattic/mcp-wordpress-remote@latest"],
            "Work with your store’s products and orders.",
        )
        .env(
            "WP_API_URL",
            "Server address",
            "Your store’s address, then /wp-json/mcp/mcp-adapter-default-server.",
        )
        .plain()
        .env(
            "WP_API_USERNAME",
            "WordPress username",
            "One with only the access you want Jatayu to have.",
        )
        .plain()
        .env(
            "WP_API_PASSWORD",
            "Application password",
            "In WordPress: Users → Profile → Application Passwords.",
        )
        .help("Needs Node.js, and the MCP Adapter plugin on your store.")
        .docs("https://developer.woocommerce.com/docs/features/mcp"),
    ]
}
