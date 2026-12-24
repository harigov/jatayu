<script lang="ts">
  // The step-by-step guide beside the client-ID field, for Google and for
  // Microsoft -- the two providers this application signs in to with a
  // client id the *person* registers, per the plan's decision not to ship a
  // built-in one. Plain prose and links rather than a wizard: registering an
  // OAuth client is done in the provider's own console, which this
  // application cannot drive for them, so the honest thing is to say exactly
  // where to click and then get out of the way.
  //
  // Its own file, and not inlined into the add-account sheet, because the
  // sheet already has a provider picker, a client-id field and a permission
  // grid competing for room, and two long walls of prose would bury all of
  // it. Collapsed by default for the same reason -- `<details>` needs no
  // store of its own, and a guide nobody has opened yet costs nothing to
  // have on screen.

  import type { MailProvider } from '../../lib/types'

  let {
    provider,
    calendar = false,
  }: {
    provider: Extract<MailProvider, 'google' | 'microsoft'>
    /** Whether to mention the calendar's own scope and API -- only true once
     *  the calendar checkbox in the sheet is ticked. */
    calendar?: boolean
  } = $props()
</script>

<details class="guide">
  <summary>How to get a client ID for {provider === 'google' ? 'Google' : 'Microsoft'}</summary>

  {#if provider === 'google'}
    <ol>
      <li>
        Create a project in the
        <a href="https://console.cloud.google.com/projectcreate" target="_blank" rel="noreferrer"
          >Google Cloud console</a
        >, if you don’t have one yet.
      </li>
      <li>
        Enable the
        <a
          href="https://console.cloud.google.com/apis/library/gmail.googleapis.com"
          target="_blank"
          rel="noreferrer">Gmail API</a
        >{#if calendar}, and the
          <a
            href="https://console.cloud.google.com/apis/library/calendar-json.googleapis.com"
            target="_blank"
            rel="noreferrer">Calendar API</a
          > for the calendar{/if}.
      </li>
      <li>
        Configure the
        <a
          href="https://developers.google.com/workspace/guides/configure-oauth-consent"
          target="_blank"
          rel="noreferrer">OAuth consent screen</a
        >, and add the Gmail{calendar ? ' and Calendar' : ''} scopes this account needs to it{#if calendar}
          . For the calendar, add both <code>calendar.readonly</code> and
          <code>calendar.events</code>, so Jatayu can add and change events{/if}.
      </li>
      <li>
        Create a <strong>Desktop app</strong> client, not “Web application”. Copy its client ID and secret
        into the fields below.
      </li>
      <li class="loud">
        Publish the app as <strong>“In production”</strong>, not “Testing”. Don’t skip this: in
        Testing mode, Google signs you out every seven days.
      </li>
    </ol>
  {:else}
    <ol>
      <li>
        Register an app in
        <a href="https://entra.microsoft.com/" target="_blank" rel="noreferrer"
          >Microsoft Entra ID</a
        >.
      </li>
      <li>
        Set supported account types to
        <strong>“Accounts in any organizational directory and personal Microsoft accounts”</strong>,
        so both a work address and an outlook.com one can sign in.
      </li>
      <li>
        Add a redirect under the <strong>“Mobile and desktop applications”</strong> platform, set to
        <code>http://localhost</code>.
      </li>
      <li>
        Add the delegated permissions <code>IMAP.AccessAsUser.All</code>,
        <code>SMTP.Send</code>{calendar ? ', ' : ' and '}<code>offline_access</code>{#if calendar},
          and <code>Calendars.ReadWrite</code>, so Jatayu can add and change events{/if}.
      </li>
      <li>
        Copy the client ID, and a client secret if Entra ID gave you one, into the fields below.
      </li>
      <li>
        At work or school, an administrator may need to approve this app, or turn on IMAP and SMTP
        AUTH for your mailbox, before you can sign in.
      </li>
    </ol>
  {/if}
</details>

<style>
  .guide {
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  summary {
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--fg-muted);
    cursor: pointer;
  }
  summary:hover {
    color: var(--fg);
  }

  ol {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin: var(--sp-3) 0 0;
    padding-left: 1.25em;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }

  li::marker {
    color: var(--fg-faint);
  }

  /* The one step that matters most -- see the module doc. Louder than the
     rest of the list without a second colour competing with the danger
     palette, which this is a caution rather than an error. */
  .loud {
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius-sm);
    background: var(--bg-hover);
    color: var(--fg);
  }

  a {
    color: var(--accent);
  }

  code {
    font-family: var(--font-mono);
    font-size: 0.92em;
    color: var(--fg-muted);
  }
</style>
