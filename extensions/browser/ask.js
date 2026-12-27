// Jatayu in the browser: the small window that asks whether a site may be
// read for a vault that is not this computer's own (reader.js), where the
// browser has no notification with buttons to ask it in. The question is the
// background's: this page shows it and says what was pressed. Closing the
// window is a no, as is leaving it unanswered.

"use strict";

(function () {
  const { ask } = globalThis.ScreenTimeUi;
  const $ = (id) => document.getElementById(id);
  const id = new URLSearchParams(location.search).get("id") || "";

  async function answer(yes) {
    $("choice").hidden = true;
    try {
      await ask("readerAnswer", { id, yes });
    } finally {
      window.close();
    }
  }

  ask("readerQuestion", { id }).then(
    ({ site, server, url }) => {
      $("title").textContent = `Read ${site} for Jatayu?`;
      $("what").textContent =
        `${server} wants to open a page on ${site} in this browser, signed ` +
        "in as you, and read it. Nothing is clicked or typed, and what is " +
        "read is sent there.";
      $("address").textContent = url
        ? `The address may change something: ${url}`
        : "";
      $("address").hidden = !url;
      $("choice").hidden = false;
    },
    (e) => {
      $("what").textContent = e.message;
    },
  );

  $("yes").addEventListener("click", () => void answer(true));
  $("no").addEventListener("click", () => void answer(false));
})();
