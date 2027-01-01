//! Code, and what builds and runs it.

use super::{Category::Code, Preset};

pub(super) fn all() -> Vec<Preset> {
    vec![
        Preset::key(
            Code,
            "github",
            "GitHub",
            "https://api.githubcopilot.com/mcp/",
            "Repositories, issues, pull requests, code search and Actions.",
        )
        .also(&["repositories", "pull requests"])
        .token(
            "Personal access token",
            "In GitHub: Settings → Developer settings → Personal access tokens.",
        )
        .help("Give the token only the repositories and permissions you want Jatayu to have.")
        .docs("https://github.com/settings/personal-access-tokens/new"),
        Preset::sign_in(
            Code,
            "gitlab",
            "GitLab",
            "https://gitlab.com/api/v4/mcp",
            "Merge requests, work items, code and pipelines on GitLab.com.",
        )
        .also(&["repositories", "merge requests"])
        .help("Your top-level group has to allow MCP access.")
        .docs("https://docs.gitlab.com/user/model_context_protocol/mcp_server/"),
        Preset::program(
            Code,
            "harness",
            "Harness",
            "npx",
            &["-y", "harness-mcp-v2@latest"],
            "Check and run pipelines, deployments and other Harness resources.",
        )
        .also(&["CI/CD", "deployments"])
        .env(
            "HARNESS_API_KEY",
            "API key",
            "In Harness: My Profile → API Keys → New API Key → Token. Starts with pat.",
        )
        .help("Needs Node.js. Jatayu can do in Harness whatever the key can.")
        .docs("https://developer.harness.io/docs/platform/harness-ai/harness-mcp-server"),
        Preset::sign_in(
            Code,
            "vercel",
            "Vercel",
            "https://mcp.vercel.com",
            "Check projects, deployments and logs.",
        )
        .docs("https://vercel.com/docs/agent-resources/vercel-mcp"),
        Preset::sign_in(
            Code,
            "cloudflare",
            "Cloudflare",
            "https://mcp.cloudflare.com/mcp",
            "Manage anything in your Cloudflare account through its API.",
        )
        .also(&["Workers", "DNS", "R2"])
        .docs(
            "https://developers.cloudflare.com/agents/model-context-protocol/cloudflare/servers-for-cloudflare/",
        ),
        Preset::sign_in(
            Code,
            "aws",
            "AWS",
            "https://aws-mcp.us-east-1.api.aws/mcp?oauth=initialize",
            "Work with your AWS account and search AWS guidance.",
        )
        .also(&["Amazon Web Services"])
        .places(&[
            ("US East (Virginia)", "https://aws-mcp.us-east-1.api.aws/mcp?oauth=initialize"),
            ("Europe (Frankfurt)", "https://aws-mcp.eu-central-1.api.aws/mcp?oauth=initialize"),
        ])
        .help("Anyone but the root user needs the AWSMCPSignInOAuthAccessPolicy permission.")
        .docs(
            "https://docs.aws.amazon.com/agent-toolkit/latest/userguide/oauth-authentication.html",
        ),
        Preset::program(
            Code,
            "azure",
            "Azure",
            "npx",
            &["-y", "@azure/mcp@latest", "server", "start"],
            "Work with the resources in your Azure subscription.",
        )
        .also(&["Microsoft Azure"])
        .help("Needs Node.js and the Azure CLI. Run “az login” once first.")
        .docs("https://github.com/microsoft/mcp/blob/main/servers/Azure.Mcp.Server/README.md"),
        Preset::sign_in(
            Code,
            "circleci",
            "CircleCI",
            "https://mcp.circleci.com/v1/mcp",
            "Check builds, read failure logs and run pipelines.",
        )
        .docs("https://circleci.com/docs/guides/toolkit/connecting-to-the-circleci-mcp-server/"),
        Preset::program(
            Code,
            "docker-hub",
            "Docker Hub",
            "docker",
            &[
                "run",
                "-i",
                "--rm",
                "-e",
                "HUB_PAT_TOKEN",
                "mcp/dockerhub",
                "--transport=stdio",
                "--username={username}",
            ],
            "Search images and manage your Docker Hub repositories.",
        )
        .gap("username", "Docker ID", "Your username on Docker Hub.")
        .env(
            "HUB_PAT_TOKEN",
            "Personal access token",
            "In Docker: Account settings → Personal access tokens.",
        )
        .help("Needs Docker, running.")
        .docs("https://docs.docker.com/docker-hub/mcp-server/"),
        Preset::program(
            Code,
            "azure-devops",
            "Azure DevOps",
            "npx",
            &["-y", "@azure-devops/mcp", "{organization}"],
            "Work items, repositories, pull requests, wikis and pipelines.",
        )
        .also(&["ADO", "Visual Studio Team Services", "Azure Boards", "Azure Repos"])
        .gap("organization", "Organization", "The name after dev.azure.com/ in your address there.")
        .help("Needs Node.js. A Microsoft sign-in opens in the browser the first time it is used.")
        .docs("https://learn.microsoft.com/en-us/azure/devops/mcp-server/remote-mcp-server"),
        Preset::sign_in(
            Code,
            "netlify",
            "Netlify",
            "https://netlify-mcp.netlify.app/mcp",
            "Create, deploy and manage your Netlify sites.",
        )
        .docs(
            "https://docs.netlify.com/build/build-with-ai/agent-setup-guides/agent-setup-overview/",
        ),
        Preset::sign_in(
            Code,
            "hugging-face",
            "Hugging Face",
            "https://huggingface.co/mcp?login",
            "Search models, datasets, papers and Spaces on the Hub.",
        )
        .also(&["HF", "models", "datasets"])
        .docs("https://huggingface.co/docs/hub/hf-mcp-server"),
        Preset::sign_in(
            Code,
            "gitlab-self-managed",
            "GitLab (self-managed)",
            "https://{host}/api/v4/mcp",
            "Merge requests, work items and pipelines on a GitLab of your own.",
        )
        .also(&["on premises"])
        .gap("host", "GitLab address", "Where you open GitLab, like gitlab.example.com.")
        .help("An administrator has to allow MCP access on your GitLab.")
        .docs("https://docs.gitlab.com/user/model_context_protocol/mcp_server/"),
        Preset::sign_in(
            Code,
            "google-cloud-run",
            "Google Cloud Run",
            "https://run.googleapis.com/mcp",
            "Deploy and check Cloud Run services.",
        )
        .also(&["gcp"])
        .google_cloud("the Cloud Run API", ""),
        Preset::key(
            Code,
            "render",
            "Render",
            "https://mcp.render.com/mcp",
            "Check services, deploys, logs and databases.",
        )
        .token("API key", "In Render: Account Settings → API Keys.")
        .docs("https://render.com/docs/mcp-server"),
        Preset::key(
            Code,
            "terraform",
            "Terraform (HCP)",
            "https://mcp.terraform.io/mcp",
            "Search the Terraform Registry and manage your HCP Terraform workspaces.",
        )
        .also(&["HashiCorp", "Terraform Cloud"])
        .token("API token", "In HCP Terraform: Account settings → Tokens.")
        .help("For organizations hosted in the United States. In beta.")
        .docs("https://developer.hashicorp.com/terraform/mcp-server/deploy/remote-mcp"),
        Preset::open(
            Code,
            "aws-knowledge",
            "AWS Knowledge",
            "https://knowledge-mcp.global.api.aws",
            "Search AWS documentation, best practices and regional availability.",
        )
        .also(&["Amazon Web Services"])
        .docs("https://awslabs.github.io/mcp/servers/aws-knowledge-mcp-server"),
        Preset::sign_in(
            Code,
            "browserstack",
            "BrowserStack",
            "https://mcp.browserstack.com/mcp",
            "Run tests on real browsers and devices and manage test cases.",
        )
        .help("It can’t test a site that runs only on your own computer.")
        .docs("https://github.com/browserstack/mcp-server"),
        Preset::sign_in(
            Code,
            "bubble",
            "Bubble",
            "https://mcp.bubble.io/mcp",
            "Create and change your Bubble apps.",
        )
        .help("Your plan’s limits apply.")
        .docs("https://manual.bubble.io/help-guides/ai/bubble-mcp"),
        Preset::sign_in(
            Code,
            "buildkite",
            "Buildkite",
            "https://mcp.buildkite.com/mcp",
            "Check builds, read job logs and investigate test failures.",
        )
        .docs("https://buildkite.com/docs/apis/mcp-server"),
        Preset::sign_in(
            Code,
            "chromatic",
            "Chromatic",
            "https://mcp.chromatic.com/mcp",
            "Read visual test builds, results and accessibility findings.",
        )
        .also(&["Storybook"])
        .docs("https://www.chromatic.com/docs/mcp/"),
        Preset::sign_in(
            Code,
            "clerk",
            "Clerk",
            "https://mcp.clerk.com/mcp",
            "Manage users and settings in your Clerk apps.",
        )
        .docs("https://clerk.com/docs/guides/ai/mcp/clerk-mcp-server"),
        Preset::open(
            Code,
            "cloudflare-docs",
            "Cloudflare Docs",
            "https://docs.mcp.cloudflare.com/mcp",
            "Search Cloudflare’s developer documentation.",
        )
        .docs(
            "https://developers.cloudflare.com/agents/model-context-protocol/cloudflare/servers-for-cloudflare/",
        ),
        Preset::sign_in(
            Code,
            "cloudinary",
            "Cloudinary",
            "https://asset-management.mcp.cloudinary.com/mcp",
            "Upload, find and manage your images and videos.",
        )
        .also(&["images", "media library"])
        .docs("https://cloudinary.com/documentation/cloudinary_llm_mcp"),
        Preset::sign_in(
            Code,
            "coderabbit",
            "CodeRabbit",
            "https://mcp.coderabbit.ai/",
            "Read pull request reviews, ask for new ones and run coding tasks.",
        )
        .places(&[
            ("United States", "https://mcp.coderabbit.ai/"),
            ("Europe", "https://mcp.eu.coderabbit.ai/"),
        ])
        .docs("https://docs.coderabbit.ai/api/mcp"),
        Preset::open(
            Code,
            "context7",
            "Context7",
            "https://mcp.context7.com/mcp",
            "Look up current documentation and code examples for libraries.",
        )
        .also(&["Upstash"])
        .help("Works without an account, within lower limits.")
        .docs("https://context7.com/docs/resources/all-clients"),
        Preset::open(
            Code,
            "deepwiki",
            "DeepWiki",
            "https://mcp.deepwiki.com/mcp",
            "Ask questions about any public GitHub repository.",
        )
        .also(&["Cognition"])
        .help("Public repositories only.")
        .docs("https://docs.devin.ai/work-with-devin/deepwiki-mcp"),
        Preset::key(
            Code,
            "devin",
            "Devin",
            "https://mcp.devin.ai/mcp",
            "Start and follow Devin sessions and ask about your repositories.",
        )
        .also(&["Cognition"])
        .token("API key", "In Devin: Settings → API keys.")
        .docs("https://docs.devin.ai/work-with-devin/devin-mcp"),
        Preset::sign_in(
            Code,
            "digitalocean",
            "DigitalOcean",
            "https://mcp.digitalocean.com/mcp",
            "Manage your apps, Droplets and databases.",
        )
        .also(&["droplets"])
        .docs("https://github.com/digitalocean-labs/mcp-digitalocean"),
        Preset::sign_in(
            Code,
            "expo",
            "Expo",
            "https://mcp.expo.dev/mcp",
            "Read Expo docs, manage EAS builds and check app store feedback.",
        )
        .also(&["EAS", "React Native"])
        .help("Some tools need a paid plan.")
        .docs("https://docs.expo.dev/eas/ai/mcp/"),
        Preset::program(
            Code,
            "firebase",
            "Firebase",
            "npx",
            &["-y", "firebase-tools@latest", "mcp"],
            "Manage your Firebase projects and their data.",
        )
        .also(&["firestore"])
        .help("Needs Node.js. Run “npx firebase-tools login” once first.")
        .docs("https://github.com/firebase/firebase-tools/blob/main/src/mcp/README.md"),
        Preset::sign_in(
            Code,
            "fly-io",
            "Fly.io",
            "https://mcp.fly.io",
            "Manage apps, machines and managed Postgres.",
        )
        .also(&["sprites"])
        .docs("https://docs.fly.io/model-context-protocol"),
        Preset::open(
            Code,
            "google-developer-knowledge",
            "Google Developer Knowledge",
            "https://developerknowledge.googleapis.com/mcp",
            "Search Google’s developer docs for Android, Firebase, Cloud and more.",
        )
        .also(&["Google Cloud docs", "Firebase docs", "Android docs"])
        .help("Works without an account, within shared limits.")
        .docs("https://developers.google.com/knowledge/mcp"),
        Preset::sign_in(
            Code,
            "heroku",
            "Heroku",
            "https://mcp.heroku.com/mcp",
            "Manage apps, add-ons and logs.",
        )
        .docs("https://devcenter.heroku.com/articles/heroku-remote-mcp-server"),
        Preset::sign_in(
            Code,
            "launchdarkly",
            "LaunchDarkly",
            "https://mcp.launchdarkly.com/mcp",
            "Create and change feature flags and read how they are doing.",
        )
        .also(&["feature flags"])
        .help("Not available for European or federal accounts.")
        .docs("https://launchdarkly.com/docs/home/getting-started/mcp-hosted"),
        Preset::program(
            Code,
            "mailgun",
            "Mailgun",
            "npx",
            &["-y", "@mailgun/mcp-server"],
            "Send email and check delivery, domains and statistics.",
        )
        .env("MAILGUN_API_KEY", "API key", "In Mailgun: API security.")
        .env("MAILGUN_API_REGION", "Region (optional)", "Type “eu” if your account is in Europe.")
        .optional()
        .plain()
        .help("Needs Node.js.")
        .docs("https://github.com/mailgun/mailgun-mcp-server"),
        Preset::open(
            Code,
            "microsoft-learn",
            "Microsoft Learn",
            "https://learn.microsoft.com/api/mcp",
            "Search and read Microsoft’s official documentation and code samples.",
        )
        .also(&["Azure docs", ".NET docs"])
        .docs("https://learn.microsoft.com/en-us/training/support/mcp"),
        Preset::sign_in(
            Code,
            "nylas",
            "Nylas",
            "https://mcp.us.nylas.com",
            "Work with email, calendars and contacts connected to Nylas.",
        )
        .places(&[
            ("United States", "https://mcp.us.nylas.com"),
            ("Europe", "https://mcp.eu.nylas.com"),
        ])
        .help("For developers. Your Nylas account needs a mailbox connected to it.")
        .docs("https://developer.nylas.com/docs/dev-guide/mcp/"),
        Preset::program(
            Code,
            "playwright",
            "Playwright",
            "npx",
            &["-y", "@playwright/mcp@latest"],
            "Open web pages and click, type and read in a browser on this computer.",
        )
        .also(&["browser automation"])
        .help("Needs Node.js 20 or later. Opens a browser window of its own.")
        .docs("https://playwright.dev/docs/getting-started-mcp"),
        Preset::sign_in(
            Code,
            "postman",
            "Postman",
            "https://mcp.postman.com/minimal",
            "Work with your API collections, workspaces and environments.",
        )
        .help("Works only with accounts in the United States.")
        .docs(
            "https://learning.postman.com/docs/reference/postman-api/postman-mcp-server/overview",
        ),
        Preset::program(
            Code,
            "postmark",
            "Postmark",
            "npx",
            &["-y", "@activecampaign/postmark-mcp"],
            "Send email, use templates and check delivery numbers.",
        )
        .env("POSTMARK_SERVER_TOKEN", "Server API token", "In Postmark: your server → API Tokens.")
        .env("DEFAULT_SENDER_EMAIL", "Send from", "An address Postmark has verified.")
        .plain()
        .env("DEFAULT_MESSAGE_STREAM", "Message stream", "Usually “outbound”.")
        .plain()
        .help("Needs Node.js. The sender has to be an address you have verified there.")
        .docs("https://github.com/activecampaign/postmark-mcp"),
        Preset::key(
            Code,
            "pulumi",
            "Pulumi",
            "https://mcp.ai.pulumi.com/mcp",
            "Ask about your stacks and cloud resources in Pulumi Cloud.",
        )
        .token("Access token", "In Pulumi Cloud: your profile → Access tokens.")
        .docs("https://www.pulumi.com/docs/ai/mcp-server/"),
        Preset::sign_in(
            Code,
            "railway",
            "Railway",
            "https://mcp.railway.com",
            "Manage projects, services and deployments.",
        )
        .docs("https://docs.railway.com/ai/mcp-server"),
        Preset::sign_in(
            Code,
            "replit",
            "Replit",
            "https://mcp.replit.com/server/mcp",
            "Create, update and publish Replit apps.",
        )
        .docs("https://docs.replit.com/platforms/mcp-server"),
        Preset::sign_in(
            Code,
            "resend",
            "Resend",
            "https://mcp.resend.com/mcp",
            "Send email and manage contacts, broadcasts and domains.",
        )
        .docs("https://resend.com/docs/mcp-server"),
        Preset::sign_in(
            Code,
            "retool",
            "Retool",
            "https://mcp.retool.com/mcp",
            "Explore and build your Retool apps and resources.",
        )
        .help("You choose what it may change when you sign in.")
        .docs("https://docs.retool.com/org-users/guides/mcp"),
        Preset::program(
            Code,
            "snyk",
            "Snyk",
            "npx",
            &["-y", "snyk@latest", "mcp", "-t", "stdio"],
            "Scan your code and dependencies for security problems.",
        )
        .also(&["Snyk Studio"])
        .env("SNYK_TOKEN", "API token", "In Snyk: Account settings → General.")
        .help("Needs Node.js. Scans count toward your plan’s limit.")
        .docs(
            "https://docs.snyk.io/agent-security/agentic-security-with-snyk-studio/quickstart-guides/cline-guide",
        ),
        Preset::sign_in(
            Code,
            "softr",
            "Softr",
            "https://mcp.softr.io/mcp",
            "Manage your Softr apps, databases and workflows.",
        )
        .docs("https://docs.softr.io/mcp/connect"),
        Preset::key(
            Code,
            "sonarqube-cloud",
            "SonarQube Cloud",
            "https://api.sonarcloud.io/mcp",
            "Check quality gates, issues and test coverage in your projects.",
        )
        .also(&["SonarCloud"])
        .places(&[
            ("Europe", "https://api.sonarcloud.io/mcp"),
            ("United States", "https://api.sonarqube.us/mcp"),
            ("Australia", "https://api.sonarqube.au/mcp"),
        ])
        .token("User token", "In SonarQube Cloud: My Account → Security.")
        .docs("https://docs.sonarsource.com/sonarqube-mcp-server/setup/sonarqube-cloud-hosted"),
        Preset::sign_in(
            Code,
            "sourcegraph",
            "Sourcegraph",
            "https://{host}/.api/mcp",
            "Search and read code across your company’s repositories.",
        )
        .also(&["code search", "Deep Search"])
        .gap(
            "host",
            "Sourcegraph address",
            "Where you open Sourcegraph, like acme.sourcegraphcloud.com.",
        )
        .scopes(&["mcp"])
        .help("Needs a paid workspace. An admin there can turn this off.")
        .docs("https://sourcegraph.com/docs/api/mcp"),
        Preset::open(
            Code,
            "svelte",
            "Svelte",
            "https://mcp.svelte.dev/mcp",
            "Read the official Svelte docs and check Svelte code.",
        )
        .also(&["SvelteKit"])
        .docs("https://svelte.dev/docs/mcp/overview"),
        Preset::key(
            Code,
            "teamcity",
            "TeamCity",
            "https://{host}/app/mcp",
            "Read build logs, check projects and trigger builds.",
        )
        .also(&["JetBrains"])
        .gap("host", "TeamCity address", "Where you open TeamCity, like acme.teamcity.com.")
        .token("Access token", "On your profile page there, under Access Tokens.")
        .help("Needs TeamCity 2026.1 or later.")
        .docs("https://www.jetbrains.com/help/teamcity/ai-agent-integration.html"),
        Preset::sign_in(
            Code,
            "workos",
            "WorkOS",
            "https://mcp.workos.com/mcp",
            "Manage organizations, users and sign-in settings.",
        )
        .docs("https://workos.com/docs/mcp"),
    ]
}
