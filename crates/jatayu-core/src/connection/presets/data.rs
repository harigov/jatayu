//! Databases, reports and searching the web.

use super::{Category::Data, Preset};

pub(super) fn all() -> Vec<Preset> {
    vec![
        Preset::key(
            Data,
            "snowflake",
            "Snowflake",
            "https://{account}.snowflakecomputing.com/api/v2/databases/{database}/schemas/{schema}/mcp-servers/{server}",
            "Query your data through an MCP server made in Snowflake.",
        )
        .gap(
            "account",
            "Account address",
            "Like acme-prod.snowflakecomputing.com. Write a hyphen for each underscore.",
        )
        .gap("database", "Database", "The one the MCP server was made in.")
        .gap("schema", "Schema", "The one the MCP server was made in.")
        .gap("server", "MCP server", "The name it was given in CREATE MCP SERVER.")
        .token(
            "Programmatic access token",
            "In Snowflake: your profile → Settings → Authentication.",
        )
        .help("Your Snowflake admin makes the MCP server. A network policy may be needed.")
        .docs("https://docs.snowflake.com/en/user-guide/snowflake-cortex/cortex-agents-mcp"),
        Preset::key(
            Data,
            "databricks",
            "Databricks",
            "https://{host}/api/2.0/mcp/sql",
            "Run SQL on your workspace’s governed tables.",
        )
        .gap(
            "host",
            "Workspace address",
            "Where you open Databricks, like dbc-a1b2c3d4.cloud.databricks.com.",
        )
        .token("Personal access token", "In your workspace: Settings → Developer → Access tokens.")
        .docs("https://docs.databricks.com/aws/en/agents/mcp-tools/databricks-sql"),
        Preset::sign_in(
            Data,
            "bigquery",
            "BigQuery",
            "https://bigquery.googleapis.com/mcp",
            "Explore datasets and run queries in BigQuery.",
        )
        .also(&["google cloud", "gcp", "sql"])
        .google_cloud("the BigQuery API", "Google charges for queries."),
        Preset::sign_in(
            Data,
            "supabase",
            "Supabase",
            "https://mcp.supabase.com/mcp",
            "Work with your Supabase projects and databases.",
        )
        .also(&["postgres"])
        .docs("https://supabase.com/docs/guides/ai-tools/mcp"),
        Preset::program(
            Data,
            "mongodb",
            "MongoDB",
            "npx",
            &["-y", "mongodb-mcp-server@latest", "--readOnly"],
            "Read and query your MongoDB databases.",
        )
        .also(&["atlas"])
        .env(
            "MDB_MCP_CONNECTION_STRING",
            "Connection string",
            "In Atlas: Connect → Drivers. Starts with mongodb+srv://.",
        )
        .help(
            "Needs Node.js. It reads and doesn’t write, unless you take --readOnly out of the \
             arguments.",
        )
        .docs("https://github.com/mongodb-js/mongodb-mcp-server"),
        Preset::sign_in(
            Data,
            "neon",
            "Neon",
            "https://mcp.neon.tech/mcp",
            "Manage Neon Postgres projects and run SQL.",
        )
        .also(&["postgres"])
        .docs("https://neon.com/docs/ai/neon-mcp-server"),
        Preset::sign_in(
            Data,
            "clickhouse",
            "ClickHouse Cloud",
            "https://mcp.clickhouse.cloud/mcp",
            "Explore databases and run read-only queries.",
        )
        .help("Turn on MCP for your service first, under Connect in ClickHouse Cloud.")
        .docs("https://clickhouse.com/docs/products/cloud/features/ai-ml/mcp/remote-mcp"),
        Preset::program(
            Data,
            "redis",
            "Redis",
            "uvx",
            &["--from", "redis-mcp-server@latest", "redis-mcp-server"],
            "Read and change data in your Redis database.",
        )
        .env("REDIS_HOST", "Host", "From your database’s connection details.")
        .plain()
        .env("REDIS_PORT", "Port (optional)", "6379 if left empty.")
        .optional()
        .plain()
        .env("REDIS_USERNAME", "Username (optional)", "From the same place.")
        .optional()
        .plain()
        .env("REDIS_PWD", "Password (optional)", "From the same place.")
        .optional()
        .env("REDIS_SSL", "Encrypted (optional)", "Type “true” if the database needs TLS.")
        .optional()
        .plain()
        .help("Needs uv.")
        .docs("https://redis.io/docs/latest/integrate/redis-mcp/install/"),
        Preset::key(
            Data,
            "perplexity",
            "Perplexity",
            "https://api.perplexity.ai/mcp",
            "Search the web and research questions with sources.",
        )
        .token("API key", "At console.perplexity.ai, under your project’s keys.")
        .help("Perplexity charges your API account for what it is used for.")
        .docs("https://docs.perplexity.ai/docs/getting-started/integrations/mcp-server"),
        Preset::open(
            Data,
            "exa",
            "Exa",
            "https://mcp.exa.ai/mcp",
            "Search the web and fetch pages.",
        )
        .help("Works without an account, within a free limit.")
        .docs("https://exa.ai/docs/get-started/exa-mcp"),
        Preset::open(
            Data,
            "firecrawl",
            "Firecrawl",
            "https://mcp.firecrawl.dev/v2/mcp",
            "Search the web and turn pages into clean text.",
        )
        .help("Works without an account, within daily limits.")
        .docs("https://docs.firecrawl.dev/mcp-server"),
        Preset::key(
            Data,
            "tavily",
            "Tavily",
            "https://mcp.tavily.com/mcp/",
            "Search the web and read, crawl and map sites.",
        )
        .token("API key", "On the first page of app.tavily.com.")
        .docs("https://docs.tavily.com/documentation/mcp"),
        Preset::sign_in(
            Data,
            "tableau",
            "Tableau",
            "https://mcp.tableau.com",
            "Find workbooks, query data sources and read views.",
        )
        .help("Tableau Cloud only.")
        .docs("https://github.com/tableau/tableau-mcp"),
        Preset::sign_in(
            Data,
            "airbyte",
            "Airbyte",
            "https://mcp.airbyte.com/mcp",
            "Manage connections and syncs and look through connector data.",
        )
        .docs("https://docs.airbyte.com/platform/airbyte-mcp"),
        Preset::sign_in(
            Data,
            "algolia",
            "Algolia",
            "https://mcp.algolia.com/mcp",
            "Search your Algolia indices and read their analytics.",
        )
        .also(&["search"])
        .help(
            "Turn on the Productivity MCP server first, under Generative AI in the Algolia \
             dashboard.",
        )
        .docs("https://www.algolia.com/doc/guides/model-context-protocol/productivity-mcp"),
        Preset::sign_in(
            Data,
            "apify",
            "Apify",
            "https://mcp.apify.com",
            "Run ready-made scrapers and read their results.",
        )
        .also(&["web scraping"])
        .help("Running scrapers can cost money.")
        .docs("https://docs.apify.com/platform/integrations/mcp"),
        Preset::key(
            Data,
            "atlan",
            "Atlan",
            "https://mcp.atlan.com/mcp",
            "Search your data catalog, lineage and glossary.",
        )
        .token("API key", "In Atlan: Settings → Developer → API keys.")
        .docs("https://docs.atlan.com/product/capabilities/atlan-ai/how-tos/remote-mcp-overview"),
        Preset::program(
            Data,
            "brave-search",
            "Brave Search",
            "npx",
            &["-y", "@brave/brave-search-mcp-server", "--transport", "stdio"],
            "Search the web, news, images and places.",
        )
        .env("BRAVE_API_KEY", "API key", "At api-dashboard.search.brave.com.")
        .help("Needs Node.js.")
        .docs("https://github.com/brave/brave-search-mcp-server"),
        Preset::sign_in(
            Data,
            "bright-data",
            "Bright Data",
            "https://mcp.brightdata.com/mcp",
            "Search the web and read pages that block scrapers.",
        )
        .docs("https://docs.brightdata.com/products/mcp-server/overview"),
        Preset::sign_in(
            Data,
            "cockroachdb",
            "CockroachDB",
            "https://cockroachlabs.cloud/mcp",
            "Inspect and query your CockroachDB Cloud clusters.",
        )
        .also(&["postgres"])
        .help("Your role needs access to the cluster.")
        .docs(
            "https://docs.cockroachlabs.com/docs/cockroachcloud/connect-to-the-cockroachdb-cloud-mcp-server",
        ),
        Preset::open(
            Data,
            "dbt",
            "dbt",
            "https://{host}/api/ai/v1/mcp/",
            "Explore models and metrics and run queries on your dbt project.",
        )
        .also(&["dbt Cloud", "dbt platform"])
        .gap("host", "dbt address", "The Access URL in your dbt account’s settings.")
        .header(
            "Authorization",
            "Personal access token",
            "Made in dbt. Type “Token ”, then the token.",
        )
        .header(
            "x-dbt-prod-environment-id",
            "Production environment ID",
            "The number in the address of your production environment’s page.",
        )
        .plain()
        .docs("https://docs.getdbt.com/docs/dbt-ai/setup-remote-mcp"),
        Preset::sign_in(
            Data,
            "fivetran",
            "Fivetran",
            "https://api.fivetran.com/mcp",
            "Check and manage data pipelines, connections and syncs.",
        )
        .docs("https://fivetran.com/docs/mcp-server"),
        Preset::sign_in(
            Data,
            "fred",
            "FRED",
            "https://mcp.stlouisfed.org",
            "Find and chart US and world economic data series.",
        )
        .also(&["St. Louis Fed"])
        .help("A FRED account is free.")
        .docs(
            "https://fred.stlouisfed.org/help/data/connecting-fred-to-ai-services/FRED-MCP-Connector",
        ),
        Preset::sign_in(
            Data,
            "hex",
            "Hex",
            "https://app.hex.tech/mcp",
            "Search projects, ask data questions and build analyses.",
        )
        .places(&[
            ("Standard", "https://app.hex.tech/mcp"),
            ("Europe", "https://eu.hex.tech/mcp"),
            ("HIPAA", "https://hc.hex.tech/mcp"),
        ])
        .docs("https://learn.hex.tech/docs/api-integrations/mcp-server"),
        Preset::key(
            Data,
            "jina",
            "Jina AI",
            "https://mcp.jina.ai/v1",
            "Read web pages and search the web and papers.",
        )
        .token("API key", "At jina.ai. One is free to start with.")
        .docs("https://github.com/jina-ai/MCP"),
        Preset::key(Data, "kagi", "Kagi", "https://mcp.kagi.com/mcp", "Search the web with Kagi.")
            .token("API key", "In your Kagi account, under API.")
            .help("Needs API credit.")
            .docs("https://help.kagi.com/kagi/api/overview.html"),
        Preset::sign_in(
            Data,
            "looker",
            "Looker",
            "https://{host}/mcp",
            "Query your Looker models and find dashboards.",
        )
        .gap("host", "Looker address", "Where you open Looker, like acme.cloud.looker.com.")
        .own_app("From the OAuth client your Looker admin registered.", None)
        .help(
            "A Looker admin turns on MCP and registers an OAuth client with the return address \
             below.",
        )
        .docs("https://docs.cloud.google.com/looker/docs/mcp"),
        Preset::sign_in(
            Data,
            "metabase",
            "Metabase",
            "https://{host}/api/metabase-mcp",
            "Search, query and chart data in your Metabase.",
        )
        .gap("host", "Metabase address", "Where you open Metabase, like acme.metabaseapp.com.")
        .help("Your admin can turn this off.")
        .docs("https://www.metabase.com/docs/latest/ai/mcp"),
        Preset::key(
            Data,
            "motherduck",
            "MotherDuck",
            "https://api.motherduck.com/mcp",
            "Query your MotherDuck databases.",
        )
        .also(&["DuckDB"])
        .token("Access token", "In MotherDuck: Settings → Access Tokens.")
        .docs(
            "https://motherduck.com/docs/key-tasks/ai-and-motherduck/mcp-workflows/connect-with-access-token",
        ),
        Preset::program(
            Data,
            "neo4j",
            "Neo4j",
            "uvx",
            &["neo4j-mcp-server"],
            "Read the schema and run Cypher on your graph database.",
        )
        .also(&["graph", "cypher", "aura"])
        .env("NEO4J_MCP_URI", "Database address", "Like neo4j+s://abcd1234.databases.neo4j.io.")
        .plain()
        .env("NEO4J_MCP_USERNAME", "Username", "Usually “neo4j”.")
        .plain()
        .env("NEO4J_MCP_PASSWORD", "Password", "The one you were given with the database.")
        .env("NEO4J_MCP_DATABASE", "Database name (optional)", "The usual one if left empty.")
        .optional()
        .plain()
        .env(
            "NEO4J_MCP_READ_ONLY",
            "Read only (optional)",
            "Type “true” to stop it from changing anything.",
        )
        .optional()
        .plain()
        .help("Needs uv.")
        .docs("https://neo4j.com/docs/mcp/current/"),
        Preset::program(
            Data,
            "pinecone",
            "Pinecone",
            "npx",
            &["-y", "@pinecone-database/mcp"],
            "Manage indexes, add records and search them.",
        )
        .env("PINECONE_API_KEY", "API key", "In the Pinecone console, under API keys.")
        .help("Needs Node.js.")
        .docs("https://docs.pinecone.io/guides/agents/mcp-server"),
        Preset::sign_in(
            Data,
            "planetscale",
            "PlanetScale",
            "https://mcp.pscale.dev/mcp/planetscale",
            "Explore your databases, run queries and check insights.",
        )
        .also(&["mysql", "postgres"])
        .help("Needs a paid database.")
        .docs("https://planetscale.com/docs/mcp-server"),
        Preset::sign_in(
            Data,
            "prisma",
            "Prisma",
            "https://mcp.prisma.io/mcp",
            "Manage Prisma Postgres databases.",
        )
        .also(&["postgres"])
        .docs("https://www.prisma.io/docs/ai/tools/mcp-server"),
        Preset::open(
            Data,
            "qdrant",
            "Qdrant Cloud",
            "https://api.cloud.qdrant.io/mcp",
            "Manage your Qdrant Cloud clusters and keys.",
        )
        .header(
            "Authorization",
            "Management key",
            "Made in Qdrant Cloud. Type “apikey ”, then the key.",
        )
        .help("It manages clusters, and doesn’t see the data in them.")
        .docs("https://qdrant.tech/documentation/qdrant-mcp/cloud"),
        Preset::sign_in(
            Data,
            "thoughtspot",
            "ThoughtSpot",
            "https://agent.thoughtspot.app/mcp",
            "Ask data questions and create liveboards.",
        )
        .help("It asks for your ThoughtSpot address when you sign in.")
        .docs("https://developers.thoughtspot.com/docs/connect-mcp-server-to-clients"),
        Preset::sign_in(
            Data,
            "turso",
            "Turso",
            "https://mcp.turso.ai/mcp",
            "Manage and query your Turso databases.",
        )
        .also(&["sqlite", "libsql"])
        .docs("https://docs.turso.tech/integrations/mcp"),
        Preset::sign_in(
            Data,
            "upstash",
            "Upstash",
            "https://mcp.upstash.com/mcp",
            "Manage Upstash Redis databases and other services.",
        )
        .also(&["qstash"])
        .docs("https://upstash.com/docs/agent-resources/mcp"),
        Preset::key(
            Data,
            "weaviate",
            "Weaviate",
            "https://{host}/v1/mcp",
            "Search and read collections in your Weaviate database.",
        )
        .gap(
            "host",
            "Cluster address",
            "Your cluster’s REST endpoint, from the Weaviate Cloud console.",
        )
        .token("Database API key", "In the Weaviate Cloud console, under your cluster’s API keys.")
        .help("MCP has to be on for the cluster.")
        .docs("https://docs.weaviate.io/weaviate/configuration/mcp-server"),
        Preset::key(
            Data,
            "you-com",
            "You.com",
            "https://api.you.com/mcp",
            "Search the web and read pages.",
        )
        .token("API key", "At you.com/platform, under API keys.")
        .docs("https://you.com/docs/build-with-agents/mcp-server"),
    ]
}
