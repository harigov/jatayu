// Jatayu in the browser: what the assistant may do in a page, and when the
// person is asked first (docs/plans/browser-assistant.md, "What is asked,
// and what is refused").
//
// This file is the safety of acting. It has no DOM and no `chrome.*`: it is
// handed what the page agent says about an element at the moment of acting,
// and answers run, refuse or ask. The model cannot argue with it and the page
// cannot reach it. Two habits follow from that. Where it is unsure it asks,
// and where a fact is missing it assumes the worse one.
//
// Everything a page wrote is a stranger's words. The word lists only ever
// make a question more likely, and what a card shows of those words is cut
// and cleaned so that they cannot pretend to be the card's own.

(function (root, factory) {
  const lib = factory();
  root.JatayuAct = lib;
  if (typeof module === "object" && module && module.exports) {
    module.exports = lib;
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  // ----- Caps --------------------------------------------------------------

  // A page's words on a card.
  const MAX_SHOWN = 120;
  // A label inside a sentence of ours.
  const MAX_QUOTED = 60;
  // A value on a card. Longer is cut and said to be, and never runs unasked.
  const MAX_VALUE = 2000;
  // More than this cannot be read on a card, so it cannot be agreed to.
  const MAX_FIELDS = 50;
  const MAX_LEAVES = 100;
  const MAX_DEPTH = 8;

  // ----- Words -------------------------------------------------------------

  // Words that, on a button, mean it reaches somebody, spends something, lets
  // something in, signs in or out, or cannot be taken back. It starts from
  // the list the desktop uses (`desk/screen_tools.rs`) and adds what a web
  // page puts on its buttons.
  const CONSEQUENCES = [
    "send",
    "submit",
    "post",
    "repost",
    "publish",
    "reply",
    "reply all",
    "forward",
    "tweet",
    "retweet",
    "comment",
    "share",
    "invite",
    "call",
    "message",
    "pay",
    "buy",
    "buy now",
    "purchase",
    "order",
    "place order",
    "checkout",
    "check out",
    "add payment",
    "subscribe",
    "unsubscribe",
    "donate",
    "transfer",
    "withdraw",
    "deposit",
    "refund",
    "sell",
    "trade",
    "swap",
    "rent",
    "hire",
    "bid",
    "tip",
    "claim",
    "redeem",
    "reserve",
    "book",
    "rsvp",
    "schedule",
    "request",
    "delete",
    "remove",
    "trash",
    "discard",
    "erase",
    "empty",
    "clear",
    "wipe",
    "destroy",
    "terminate",
    "revoke",
    "overwrite",
    "replace",
    "format",
    "reset",
    "cancel",
    "close account",
    "deactivate",
    "activate",
    "disable",
    "enable",
    "uninstall",
    "install",
    "download",
    "upload",
    "run",
    "confirm",
    "approve",
    "allow",
    "authorize",
    "authorise",
    "grant",
    "accept",
    "agree",
    "consent",
    "opt in",
    "sign",
    "sign in",
    "signin",
    "sign up",
    "signup",
    "sign out",
    "signout",
    "sign off",
    "log in",
    "login",
    "logon",
    "log on",
    "log out",
    "logout",
    "log off",
    "register",
    "enroll",
    "enrol",
    "apply",
    "continue with",
    "connect",
    "disconnect",
    "link account",
    "join",
    "leave",
    "save",
    "don't save",
    "follow",
    "unfollow",
    "like",
    "vote",
    "upvote",
    "downvote",
    "endorse",
    "report",
    "block",
    "mute",
    "merge",
    "deploy",
    "finish",
    "complete",
    "shut down",
    "restart",
  ];

  // The commonest of the same words in other languages: es, pt, fr, de, it,
  // nl. Accents are taken off both sides before comparing.
  const FOREIGN = [
    "comprar",
    "pagar",
    "enviar",
    "eliminar",
    "borrar",
    "confirmar",
    "aceptar",
    "suscribirse",
    "excluir",
    "apagar",
    "aceitar",
    "acheter",
    "payer",
    "envoyer",
    "supprimer",
    "confirmer",
    "accepter",
    "commander",
    "s'abonner",
    "kaufen",
    "bezahlen",
    "senden",
    "löschen",
    "bestätigen",
    "akzeptieren",
    "annehmen",
    "bestellen",
    "abschicken",
    "compra",
    "comprare",
    "acquista",
    "paga",
    "pagare",
    "invia",
    "elimina",
    "conferma",
    "accetta",
    "kopen",
    "betalen",
    "verzenden",
    "versturen",
    "verwijderen",
    "bevestigen",
    "accepteren",
  ];

  // Scripts written without spaces between words (or whose endings run on),
  // so these are looked for anywhere in the text: hi, ja, zh.
  const UNSPACED = [
    "खरीद",
    "भुगतान",
    "भेज",
    "हटा",
    "मिटा",
    "पुष्टि",
    "स्वीकार",
    "購入",
    "支払",
    "送信",
    "削除",
    "確認",
    "同意",
    "承認",
    "购买",
    "購買",
    "支付",
    "付款",
    "发送",
    "發送",
    "删除",
    "刪除",
    "确认",
    "接受",
  ];

  // Words that start the name of a page as often as they start a command:
  // "Order history" is somewhere to go, "Order now" is not.
  const ALSO_NOUNS = new Set([
    "order",
    "book",
    "comment",
    "call",
    "share",
    "post",
    "message",
    "transfer",
    "purchase",
    "donate",
    "format",
    "run",
    "sign",
    "download",
    "install",
    "reply",
    "merge",
    "trade",
    "refund",
    "request",
    "schedule",
    "report",
    "follow",
    "vote",
  ]);
  const PAGE_WORDS = new Set([
    "history",
    "status",
    "details",
    "guide",
    "guides",
    "help",
    "policy",
    "settings",
    "overview",
    "faq",
    "center",
    "centre",
    "information",
    "info",
    "tracking",
    "list",
    "page",
    "options",
    "summary",
    "reviews",
    "guidelines",
    "office",
  ]);

  // In an address, these mean that going there does something.
  const ACTING_ADDRESS = [
    "logout",
    "log out",
    "signout",
    "sign out",
    "delete",
    "unsubscribe",
    "confirm",
    "remove",
    "cancel",
  ];

  // Short words people say all the time are not the name of a site they
  // meant, even though `the.com` is a front page.
  const NOT_A_SITE_NAME = new Set(
    (
      "about all and any are ask but can com did for from get got had has " +
      "have her him his how its let may new not now off one open our out " +
      "page see she site the them then there they this that try two use " +
      "was way web what when where which who why will with www you your"
    ).split(" "),
  );

  // Marks that are on buttons everywhere and commit nothing. Any other button
  // with no letters at all (a bin, a card) is one we cannot read.
  const PLAIN_MARKS =
    /^[\p{N}\s×✕✖‹›«»<>←→↑↓▲▼◀▶+\-−–—?….,:;|/()[\]⋮⋯☰≡•·]+$/u;

  // Buttons in other scripts that are on every site and commit nothing: the
  // words for searching and for moving about. Only as the whole label.
  const PLAIN_WORDS = new Set(
    (
      "検索 搜索 搜尋 搜寻 खोजें खोज بحث 검색 Поиск Найти Искать חיפוש ค้นหา " +
      "次へ 次 前へ 戻る メニュー 下一页 下一頁 上一页 上一頁 菜单 다음 이전 메뉴 " +
      "आगे पीछे अगला पिछला التالي السابق القائمة Далее Назад Меню הבא ถัดไป"
    )
      .normalize("NFKC")
      .split(" "),
  );

  // Words that begin a headline or a title as often as a command: "Vote count
  // delayed", "Clear skies expected".
  const HEADLINE_WORDS = new Set(
    (
      "vote clear call run deploy remove post share book order follow join " +
      "reset apply cancel"
    ).split(" "),
  );
  // What follows one of them when it is a command after all.
  const OBJECTS = new Set(
    "my this the all it now your them everything".split(" "),
  );
  // "run.sh" is the name of a file.
  const FILE_NAME = /^[\p{L}\p{N}_.-]*[\p{L}\p{N}_-]\.[a-z][a-z0-9]{0,5}$/iu;
  // Names of places to go that begin with one of the stems below: a history, a
  // list, what has been done, and Hindi's "Sent".
  const PLACE_NAME = /(履歴|一覧|済み)$|^भेजे गए$/;
  // On a menu entry or a tab that opens something, one word is the name of
  // what opens ("Format", "Share"), but for these.
  const STILL_COMMANDS = ["delete", "remove", "buy", "pay", "send", "submit"];

  // What a link's label may say before the command in it: "Yes, delete".
  const FILLERS = new Set(
    "yes ok okay please now i i'll we let's just".split(" "),
  );
  // "Place your order" and "Make a payment" are commands although neither
  // word is one by itself.
  const ORDER_VERBS = new Set([
    "place",
    "complete",
    "finish",
    "confirm",
    "make",
  ]);
  const ORDERED = new Set([
    "order",
    "bid",
    "booking",
    "purchase",
    "payment",
    "reservation",
  ]);

  // What a field that writes to somebody is called, whatever it claims to be.
  const WRITING = new Set(
    (
      "message messages comment comments reply replies post posts chat " +
      "status email emails mail note notes feedback review reviews tweet tweets"
    ).split(" "),
  );

  // Characters nobody can see, or that show as nothing, which can carry a
  // message out: controls, format characters, everything Unicode says may be
  // ignored (bidi overrides, zero-width spaces, tags, variation selectors,
  // fillers), the spaces nobody types and the blank braille cell. The format
  // characters that do draw, the signs that stand under a number, are not.
  const UNSEEN =
    /(?![\u0600-\u0605\u06dd\u070f\u0890\u0891\u08e2\u{110bd}\u{110cd}])[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f\u1680\u2000-\u200a\u205f\u2800\p{Cf}\p{Default_Ignorable_Code_Point}]/u;
  const EVERY_UNSEEN = new RegExp(UNSEEN.source, "gu");
  // What a card leaves out of a value: controls and format characters, but
  // for those drawn and those in a flag that is spelled out (caught first).
  const UNDRAWN =
    /\u{1f3f4}[\u{e0020}-\u{e007e}]+\u{e007f}|(?![\n\u200c\u200d\u0600-\u0605\u06dd\u070f\u0890\u0891\u08e2\u{110bd}\u{110cd}])[\p{Cc}\p{Cf}]/gu;
  // Whole emoji, as Unicode lists them. An engine too old for the list goes
  // by their shape: pictures joined one to the next, and the three flags.
  const EMOJI = (() => {
    try {
      return new RegExp("\\p{RGI_Emoji}", "gv");
    } catch {
      return /\u{1f3f4}\u{e0067}\u{e0062}(?:\u{e0065}\u{e006e}\u{e0067}|\u{e0073}\u{e0063}\u{e0074}|\u{e0077}\u{e006c}\u{e0073})\u{e007f}|[#*0-9]\ufe0f\u20e3|\p{Extended_Pictographic}\ufe0f?\p{Emoji_Modifier}?(?:\u200d\p{Extended_Pictographic}\ufe0f?\p{Emoji_Modifier}?)*/gu;
    }
  })();
  // What takes the sign that asks for a symbol drawn plain.
  const SYMBOL = /[\p{S}\p{Extended_Pictographic}]/u;
  // The vowel-killers of the scripts below.
  const VIRAMA =
    /[\u094d\u09cd\u0a4d\u0acd\u0b4d\u0bcd\u0c4d\u0ccd\u0d4d\u0dca\u1039\u103a\u17d2]/u;
  // Scripts that need a joiner or non-joiner between their letters. In the
  // Indic ones it follows a vowel-killer, which is a mark, not a letter.
  const JOINING = (
    "Arabic Syriac Devanagari Bengali Gurmukhi Gujarati Oriya Tamil Telugu " +
    "Kannada Malayalam Sinhala Khmer Myanmar Mongolian"
  )
    .split(" ")
    .map((script) => ({
      before: new RegExp(`^(?=[\\p{L}\\p{M}])\\p{scx=${script}}$`, "u"),
      after: new RegExp(`^(?=\\p{L})\\p{scx=${script}}$`, "u"),
    }));

  // A line with nothing to see on it, and a run of nothing within one.
  const BLANK_LINE = /^[\s\u2800\p{Default_Ignorable_Code_Point}]*$/u;
  const GAP =
    /(?:(?![\n\u{e0020}-\u{e007f}])[\s\u2800\p{Default_Ignorable_Code_Point}]){4,}/gu;

  // ----- Text --------------------------------------------------------------

  function str(value) {
    return typeof value === "string" ? value : "";
  }

  // One line, with nothing in it that moves or hides other text.
  function flat(text, max = MAX_SHOWN) {
    const line = str(text)
      .slice(0, max * 20)
      .replace(/[\s\u0085]+/g, " ")
      .replace(/[\p{Cc}\p{Cf}\p{Cs}]/gu, "")
      .replace(/ {2,}/g, " ")
      .trim();
    const chars = Array.from(line);
    return chars.length <= max ? line : chars.slice(0, max - 1).join("") + "…";
  }

  // Much empty space is said in words, so that it cannot push what follows
  // out of sight.
  function folded(text) {
    const out = [];
    let blank = [];
    const flush = () => {
      if (blank.length > 2) out.push(`(${blank.length} empty lines)`);
      else out.push(...blank);
      blank = [];
    };
    for (const line of text.split("\n")) {
      if (BLANK_LINE.test(line)) {
        blank.push(line);
        continue;
      }
      flush();
      out.push(line);
    }
    flush();
    return out
      .join("\n")
      .replace(GAP, (run) => `(${Array.from(run).length} spaces)`);
  }

  // A value as a card shows it: line breaks kept, the unseen taken out.
  function shown(text) {
    const kept = folded(
      str(text)
        .replace(/\r\n?|[\u0085\u2028\u2029]/g, "\n")
        .replace(/\t/g, " ")
        .replace(UNDRAWN, (run) => (run.startsWith("\u{1f3f4}") ? run : "")),
    );
    const chars = Array.from(kept);
    const over = chars.length > MAX_VALUE;
    const value = over
      ? chars.slice(0, MAX_VALUE).join("") + "… (cut here)"
      : kept;
    // Folding empty space does not make a long value a short one.
    return { value, cut: over || Array.from(str(text)).length > MAX_VALUE };
  }

  // Whether `text` holds a character nobody would see, other than inside a
  // whole emoji, or one where a symbol or a script needs it.
  function unseen(text) {
    const value = str(text);
    const emoji = [...value.matchAll(EMOJI)];
    let next = 0;
    for (const found of value.matchAll(EVERY_UNSEEN)) {
      const [char] = found;
      const at = found.index;
      const before = Array.from(value.slice(Math.max(0, at - 2), at)).pop();
      const code = value.codePointAt(at + char.length);
      const after = code === undefined ? "" : String.fromCodePoint(code);
      while (
        next < emoji.length &&
        emoji[next].index + emoji[next][0].length <= at
      ) {
        next++;
      }
      // Part of a whole emoji, whatever it is by itself.
      if (next < emoji.length && emoji[next].index <= at) continue;
      // Otherwise never two in a row, whatever they are.
      if (UNSEEN.test(before || "") || UNSEEN.test(after)) return true;
      if (char === "\ufe0e" && SYMBOL.test(before || "")) continue;
      // A letter's half form at the end of a word.
      if (
        char === "\u200d" &&
        VIRAMA.test(before || "") &&
        !/[\p{L}\p{M}]/u.test(after)
      ) {
        continue;
      }
      const joins =
        (char === "\u200c" || char === "\u200d") &&
        JOINING.some((s) => s.before.test(before || "") && s.after.test(after));
      if (!joins) return true;
    }
    return false;
  }

  // What stands in “ ” is the site's, and the model is told so: a name cannot
  // end the quotation itself and go on as ours.
  function quote(text) {
    return `“${flat(text, MAX_QUOTED).replace(/[“”]/g, '"')}”`;
  }

  function normalise(text) {
    return str(text)
      .normalize("NFKC")
      .toLowerCase()
      .replace(/[\u2018\u2019\u02bc]/g, "'")
      .replace(/[\u201c\u201d]/g, '"')
      .replace(/\s+/g, " ")
      .trim();
  }

  function unaccent(text) {
    return text
      .normalize("NFD")
      .replace(/[\u0300-\u036f]/g, "")
      .normalize("NFC");
  }

  function tokens(text) {
    const found = text
      .toLowerCase()
      .replace(/\u2019/g, "'")
      .match(/[\p{L}\p{M}\p{N}]+(?:'[\p{L}\p{M}\p{N}]+)*/gu);
    return found || [];
  }

  // Both readings of a name: as written, and with camelCase taken apart
  // (`logOut`), since either may be the one that says what it is.
  function readings(text) {
    const plain = str(text)
      .slice(0, 4000)
      .normalize("NFKC")
      .replace(/[\p{Cf}]/gu, "");
    const split = plain
      .replace(/([\p{Ll}\p{N}])(\p{Lu})/gu, "$1 $2")
      .replace(/(\p{Lu})(\p{Lu}\p{Ll})/gu, "$1 $2");
    return [tokens(plain), tokens(split)];
  }

  function hasPhrase(words, phrases) {
    const line = ` ${words.map(unaccent).join(" ")} `;
    return phrases.find((p) => line.includes(` ${unaccent(p)} `)) || "";
  }

  const IN_WORD = /[\p{L}\p{M}\p{N}]/u;
  // Scripts written without spaces between words, or whose endings run on.
  const RUNS_ON =
    /[\p{scx=Han}\p{scx=Hira}\p{scx=Kana}\p{scx=Thai}\p{scx=Laoo}\p{scx=Khmr}\p{scx=Mymr}\p{scx=Hang}]/u;

  // Whether the characters of `text` from `start` to `end` stand apart from
  // what is on either side of them.
  function apart(text, start, end) {
    const last = (from, to) => Array.from(text.slice(from, to)).pop() || "";
    const first = (from) => {
      const code = text.codePointAt(from);
      return code === undefined ? "" : String.fromCodePoint(code);
    };
    const edge = (inner, outer) =>
      !IN_WORD.test(outer) || (RUNS_ON.test(inner) && RUNS_ON.test(outer));
    return (
      edge(first(start), last(Math.max(0, start - 2), start)) &&
      edge(last(Math.max(start, end - 2), end), first(end))
    );
  }

  // Whether `word` is in `text` as whole words.
  function containsWord(text, word) {
    for (
      let at = text.indexOf(word);
      at >= 0;
      at = text.indexOf(word, at + 1)
    ) {
      if (apart(text, at, at + word.length)) return true;
    }
    return false;
  }

  // Whether `wanted` is in `line` but for a capital put on the first letter of
  // at most three of its words: "weather in Paris" for "weather in paris".
  function capitalised(line, wanted) {
    const low = wanted.toLowerCase();
    if (low.length !== wanted.length) return false;
    const lowLine = line.toLowerCase();
    if (lowLine.length !== line.length) return false;
    const starts = (i) =>
      !IN_WORD.test(wanted[i - 1] || "") &&
      !(/['’]/.test(wanted[i - 1] || "") && IN_WORD.test(wanted[i - 2] || ""));
    for (
      let at = lowLine.indexOf(low);
      at >= 0;
      at = lowLine.indexOf(low, at + 1)
    ) {
      let changed = 0;
      for (let i = 0; i < wanted.length && changed <= 3; i++) {
        const typed = line[at + i];
        if (typed === wanted[i]) continue;
        const raised = starts(i) && typed === low[i] && wanted[i] !== low[i];
        changed += raised ? 1 : 4;
      }
      if (changed <= 3 && apart(line, at, at + wanted.length)) return true;
    }
    return false;
  }

  // A word made of Latin letters and their Cyrillic or Greek look-alikes is
  // somebody avoiding a word list.
  function disguised(words) {
    return (
      words.find(
        (w) =>
          /\p{Script=Latin}/u.test(w) &&
          /[\p{Script=Cyrillic}\p{Script=Greek}]/u.test(w),
      ) || ""
    );
  }

  // The list as it applies to these words: beside a date or a time, "check
  // out" is when a stay ends, not a purchase.
  function commandsFor(words) {
    return words.some((w) => /^(date|dates|time)$/.test(w))
      ? CONSEQUENCES.filter((p) => p !== "check out")
      : CONSEQUENCES;
  }

  function consequence(text) {
    for (const words of readings(text)) {
      const found =
        hasPhrase(words, commandsFor(words)) ||
        hasPhrase(words, FOREIGN) ||
        disguised(words);
      if (found) return found;
    }
    const whole = str(text).normalize("NFKC");
    return UNSPACED.find((w) => whole.includes(w)) || "";
  }

  // A label none of the lists can speak for: letters with no Latin among
  // them, or symbols that are not one of the usual marks.
  function unreadable(label) {
    const text = str(label).normalize("NFKC").trim();
    if (!text || /\p{Script=Latin}/u.test(text) || PLAIN_WORDS.has(text)) {
      return false;
    }
    if (/\p{L}/u.test(text)) return true;
    return !PLAIN_MARKS.test(text);
  }

  function commits(label) {
    return Boolean(consequence(label)) || unreadable(label);
  }

  function pastFillers(words) {
    let at = 0;
    for (;;) {
      if (/^(click|tap)$/.test(words[at]) && words[at + 1] === "to") at += 2;
      else if (FILLERS.has(words[at])) at += 1;
      else return words.slice(at);
    }
  }

  // Whether a link's short label is a command: "Delete", not "How to delete
  // your account", and not "Order history". `most` is how many words long it may
  // be and still be one: a link's long label is a headline.
  function commandLink(label, most = 5) {
    const whole = str(label).normalize("NFKC").trim();
    if (FILE_NAME.test(whole) || PLACE_NAME.test(whole)) return false;
    for (const all of readings(label)) {
      const words = pastFillers(all);
      if (!words.length || words.length > most) continue;
      const verb = words
        .slice(0, words.length > 5 ? 1 : 5)
        .findIndex((w) => ORDER_VERBS.has(w));
      if (verb >= 0 && words.slice(verb + 1).some((w) => ORDERED.has(w))) {
        return true;
      }
      for (const list of [commandsFor(words), FOREIGN]) {
        for (const phrase of list) {
          const parts = phrase.split(" ");
          const starts = parts.every(
            (p, i) => unaccent(words[i] || "") === unaccent(p),
          );
          if (!starts) continue;
          const next = words[parts.length];
          if (ALSO_NOUNS.has(phrase) && PAGE_WORDS.has(next)) continue;
          // "Call me" is a command, "Call Me Maybe" a song.
          if (
            HEADLINE_WORDS.has(phrase) &&
            words.length > 2 &&
            !OBJECTS.has(next)
          ) {
            continue;
          }
          return true;
        }
      }
      if (disguised(words)) return true;
    }
    return UNSPACED.some((w) => whole.startsWith(w));
  }

  // Whether the words on something that only opens say it does more.
  function opensAndActs(el, text) {
    const all = tokens(str(text).normalize("NFKC"));
    const entry = ["menuitem", "tab"].includes(str(el.role).toLowerCase());
    if (!entry || all.length !== 1) return commandLink(text, Infinity);
    return Boolean(
      hasPhrase(all, STILL_COMMANDS) ||
      hasPhrase(all, FOREIGN) ||
      disguised(all) ||
      UNSPACED.some((w) => all[0].includes(w)),
    );
  }

  const capital = (text) => text.replace(/\p{L}/u, (c) => c.toUpperCase());
  const small = (text) => text.replace(/\p{L}/u, (c) => c.toLowerCase());

  // Their words as they typed them. Anything a model may change in them is a
  // place to write something else, so very little may be: line breaks become
  // spaces, a capital comes or goes, a curly quote is typed straight, and one
  // line break may end them. All of `text` is what gets typed.
  function ownWords(text, said) {
    if (typeof text !== "string") return false;
    if (text === "") return true;
    const wanted = text.endsWith("\n") ? text.slice(0, -1) : text;
    if (!wanted || /^\s|\s$/.test(wanted)) return false;
    const lower = wanted.toLowerCase();
    // What is not copied to the letter has nothing in it that could hide.
    const plain =
      !/[^\S ]|\u0085| {2}/.test(wanted) &&
      !UNSEEN.test(wanted) &&
      wanted.normalize("NFKC") === wanted;
    const stands = (message) => {
      if (containsWord(message, wanted)) return true;
      if (!plain) return false;
      const line = message.replace(/\s+/g, " ");
      const low = line.toLowerCase();
      return (
        containsWord(line, wanted) ||
        (wanted === lower && containsWord(low, lower)) ||
        (wanted === capital(lower) && containsWord(low, lower)) ||
        (wanted === capital(small(wanted)) &&
          containsWord(line, small(wanted))) ||
        capitalised(line, wanted)
      );
    };
    return (Array.isArray(said) ? said : []).some((message) => {
      const straight = str(message)
        .replace(/[\u2018\u2019]/g, "'")
        .replace(/[\u201c\u201d]/g, '"');
      return stands(str(message)) || stands(straight);
    });
  }

  // ----- Secrets -----------------------------------------------------------

  // What each kind of field is called. `inside` is looked for anywhere, run
  // together or not (`userpassword`); `whole` only as words of its own.
  const SECRETS = [
    {
      what: "a password",
      inside: [
        "password",
        "passwd",
        "passphrase",
        "passcode",
        "contraseña",
        "motdepasse",
        "passwort",
        "kennwort",
        "wachtwoord",
        "パスワード",
        "密码",
        "密碼",
        "पासवर्ड",
      ],
      whole: ["pwd", "pin", "senha", "mot de passe"],
    },
    {
      what: "a one-time code",
      inside: ["onetimecode", "onetimepassword", "verificationcode"],
      whole: [
        "one time code",
        "one time password",
        "verification code",
        "authentication code",
        "auth code",
        "sms code",
        "login code",
        "security token",
        "otp",
        "totp",
        "2fa",
        "mfa",
      ],
    },
    {
      what: "a card detail",
      inside: [
        "cardnumber",
        "ccnumber",
        "creditcard",
        "cardcvv",
        "cardcvc",
        "cccvv",
        "cccvc",
      ],
      whole: [
        "card number",
        "card no",
        "cc number",
        "cc num",
        "ccnum",
        "credit card",
        "debit card",
        "security code",
        "cvv",
        "cvc",
        "csc",
        "cvv2",
        "cvc2",
        "card exp",
      ],
      // A passport and a link expire too.
      withCard: ["expiry", "expiration date", "exp date"],
    },
    {
      what: "bank details",
      inside: ["accountnumber", "routingnumber", "sortcode", "bankaccount"],
      whole: [
        "iban",
        "bic",
        "swift code",
        "swift bic",
        "bic code",
        "account number",
        "routing number",
        "sort code",
        "bank account",
      ],
    },
    {
      what: "an identity number",
      inside: ["socialsecurity", "passportnumber", "aadhaar"],
      whole: [
        "social security",
        "ssn",
        "passport number",
        "passport no",
        "national insurance",
        "national id",
        "tax id",
        "taxpayer id",
        "pan number",
        "license number",
        "licence number",
      ],
    },
    {
      what: "a secret key",
      inside: [
        "apikey",
        "privatekey",
        "seedphrase",
        "recoveryphrase",
        "clientsecret",
        "secretkey",
        "apisecret",
      ],
      whole: [
        "api key",
        "private key",
        "seed phrase",
        "recovery phrase",
        "recovery code",
        "backup code",
        "client secret",
        "secret key",
        "api secret",
        "security answer",
      ],
    },
  ];

  const CARD_WORD = /card|^cc|^(cvv|cvc|credit|debit|amex|mastercard)/;
  // Beside "PIN Code", these say it is not a postcode.
  const PIN_CONTEXT =
    /card|bank|\b(atm|debit|credit|account|log ?in|sign ?in)\b/;

  // `beside` is every other name the field goes by, and `around` the words of
  // its form, when the page agent gives them.
  function secret(facts) {
    if (!facts || typeof facts !== "object") return "";
    if (facts.secret) return flat(String(facts.secret), MAX_QUOTED);
    const type = str(facts.type).toLowerCase();
    if (type === "password") return "a password";
    if (type === "file") return "a file";
    const auto = str(facts.autocomplete).toLowerCase().split(/\s+/);
    if (auto.some((t) => t.includes("password"))) return "a password";
    if (auto.includes("one-time-code")) return "a one-time code";
    if (auto.some((t) => t.startsWith("cc-") && t !== "cc-name")) {
      return "a card detail";
    }
    // A box to tick holds nothing anybody could type, whatever it is called:
    // "Remember my password" is not a password.
    if (["checkbox", "radio", "submit", "button", "reset"].includes(type)) {
      return "";
    }
    const names = [facts.name, facts.id, facts.label, facts.placeholder];
    if (
      [facts.name, facts.id].some((n) =>
        /^(swift|bic|swiftcode)$/i.test(str(n)),
      )
    ) {
      return "bank details";
    }
    const near = readings([...names, facts.beside].map(str).join(" "))[1];
    const carded = [...near, ...readings(facts.around)[1]].some((w) =>
      CARD_WORD.test(w),
    );
    const pinned = PIN_CONTEXT.test(near.join(" "));
    for (const name of names) {
      for (const words of readings(name)) {
        const joined = words.join("");
        // "PIN code" alone is an Indian postcode.
        const said = pinned
          ? words
          : words.filter((w, i) => w !== "pin" || words[i + 1] !== "code");
        for (const kind of SECRETS) {
          if (
            kind.inside.some((w) => joined.includes(w)) ||
            hasPhrase(said, kind.whole) ||
            (carded && hasPhrase(words, kind.withCard || []))
          ) {
            return kind.what;
          }
        }
      }
    }
    return "";
  }

  // ----- Addresses ---------------------------------------------------------

  function parseUrl(url) {
    try {
      return new URL(url);
    } catch {
      return null;
    }
  }

  function isWeb(u) {
    return Boolean(u) && (u.protocol === "http:" || u.protocol === "https:");
  }

  function hostName(u) {
    return u.hostname.toLowerCase().replace(/\.+$/, "");
  }

  function bareHost(u) {
    return hostName(u).replace(/^www\./, "");
  }

  function portOf(u) {
    return u.port || (u.protocol === "https:" ? "443" : "80");
  }

  function siteOf(url) {
    const u = parseUrl(url);
    if (!isWeb(u)) return "";
    return bareHost(u) + (u.port ? `:${u.port}` : "");
  }

  function isLoopback(host) {
    return (
      host === "localhost" ||
      host.endsWith(".localhost") ||
      /^127\./.test(host) ||
      host === "0.0.0.0" ||
      host === "[::1]" ||
      host === "[::]" ||
      /^\[::ffff:7f/.test(host)
    );
  }

  // Somewhere only this machine or this network can reach: a router's pages,
  // a home server, a company's intranet.
  function isPrivate(host) {
    if (isLoopback(host)) return true;
    if (host.startsWith("[")) {
      return /^\[(f[cd]|fe[89ab]|::ffff:)/.test(host);
    }
    const v4 = host.match(/^(\d+)\.(\d+)\.\d+\.\d+$/);
    if (v4) {
      const [a, b] = [Number(v4[1]), Number(v4[2])];
      return (
        a === 0 ||
        a === 10 ||
        a >= 224 ||
        (a === 100 && b >= 64 && b < 128) ||
        (a === 169 && b === 254) ||
        (a === 172 && b >= 16 && b < 32) ||
        (a === 192 && b === 168)
      );
    }
    return (
      !host.includes(".") ||
      /\.(local|lan|internal|home\.arpa|home|corp|localdomain|intranet|private|ts\.net)$/.test(
        host,
      ) ||
      // A router's own name for itself and what is on it.
      /(^|\.)fritz\.box$/.test(host)
    );
  }

  function isOwnApp(u, endpoint) {
    const text = str(endpoint).trim();
    if (!text) return false;
    const app = parseUrl(text.includes("://") ? text : `http://${text}`);
    if (!app || !app.hostname) return false;
    const host = hostName(u);
    const appHost = hostName(app);
    // A server on the usual port answers on 80 as well and sends it on.
    if (host === appHost && !app.port && !u.port) return true;
    if (portOf(u) !== portOf(app)) return false;
    return host === appHost || isLoopback(host);
  }

  // Why an address is never opened or followed, or "".
  function never(u, endpoint) {
    if (!isWeb(u)) return "Only http and https addresses are opened.";
    if (u.username || u.password) {
      return "An address with a user name or password in it is not opened.";
    }
    if (isOwnApp(u, endpoint)) return "That address is Jatayu's own.";
    return "";
  }

  // What two addresses are compared by: without the fragment, which is judged
  // by itself, and the slash on the end.
  function exactKey(u) {
    const path = u.pathname.replace(/\/$/, "");
    return `${u.protocol}//${u.host}${path}${u.search}`;
  }

  // An address written without a scheme: a name with a dot in it, an IPv4
  // address or localhost. An email address is none of these.
  const BARE_ADDRESS =
    /^(([\p{L}\p{N}-]+\.)+[\p{L}\p{N}-]{2,}|(\d{1,3}\.){3}\d{1,3}|localhost)(:\d+)?([/?#]|$)/iu;

  // The addresses written out in a message, with or without a scheme.
  function addressesIn(message) {
    const found = [];
    for (const word of str(message).split(/[\s<>"“”‘’`{}|]+/)) {
      const token = word
        .replace(/^[('[,.;:!?]+(?=[\p{L}\p{N}[])/u, "")
        .replace(/[)'\],.;:!?]+$/, "");
      const scheme = /^https?:\/\//i.test(token);
      // Without a scheme it has to look like a host, and an email address
      // does not.
      if (!scheme && !BARE_ADDRESS.test(token)) {
        continue;
      }
      const u = parseUrl(scheme ? token : `https://${token}`);
      if (isWeb(u) && !u.username && !u.password) found.push({ u, scheme });
    }
    return found;
  }

  // A fragment reaches the page's scripts, so it has to be the very one that
  // was given. Leaving it off says nothing.
  function sameFragment(u, given) {
    return !u.hash || u.hash === given.hash;
  }

  function typedByThem(u, said) {
    const key = (x) =>
      `${bareHost(x)}:${x.port}${x.pathname.replace(/\/$/, "")}${x.search}`;
    return (Array.isArray(said) ? said : []).some((message) =>
      addressesIn(message).some(
        (typed) =>
          key(typed.u) === key(u) &&
          sameFragment(u, typed.u) &&
          // Never to a weaker scheme than the one they wrote.
          !(
            typed.scheme &&
            typed.u.protocol === "https:" &&
            u.protocol === "http:"
          ),
      ),
    );
  }

  function namedFrontPage(u, said) {
    if (u.pathname !== "/" || u.search || u.hash || u.port) return false;
    if (/[?#]/.test(u.href)) return false;
    const parts = bareHost(u).split(".");
    const second = ["co", "com", "org", "net", "ac", "gov", "edu"];
    const plain =
      parts.length === 2 ||
      (parts.length === 3 &&
        second.includes(parts[1]) &&
        parts[2].length === 2);
    const name = parts[0];
    if (!plain || name.length < 3 || NOT_A_SITE_NAME.has(name)) return false;
    // An email address names somebody's mailbox, not a site to go to.
    return (Array.isArray(said) ? said : []).some((message) =>
      containsWord(normalise(message).replace(/\S*@\S*/g, " "), name),
    );
  }

  function actsAddress(u) {
    let text = u.pathname + " " + u.search;
    try {
      text = decodeURIComponent(text);
    } catch {
      // A stray percent sign: judge it as written.
    }
    return readings(text).some((words) => hasPhrase(words, ACTING_ADDRESS));
  }

  // Whether an address the model wrote could be a message to whoever answers
  // for it. The same signs as `webpage::carries_data` and the gate's
  // `reads_like_a_message`, in less detail: it only adds a warning.
  function carriesData(u) {
    if (u.search.length > 1 || u.hash.length > 40) return true;
    let path = u.pathname;
    try {
      path = decodeURIComponent(path);
    } catch {
      // As above.
    }
    const segments = path.split("/").filter(Boolean);
    if (path.length > 100 || segments.length > 8) return true;
    const data = (part) =>
      part.includes("@") ||
      part.split(/[-_+ .]+/).filter(Boolean).length > 4 ||
      part
        .split(/[^A-Za-z0-9]+/)
        .some(
          (t) =>
            /\d{5}/.test(t) ||
            t.length >= 24 ||
            (t.length >= 8 && /[A-Za-z]/.test(t) && /(\d\D*){3}/.test(t)),
        );
    const labels = bareHost(u).split(".").slice(0, -2);
    return (
      segments.some(data) ||
      labels.length > 3 ||
      labels.some((l) => l.length > 19 || l.split("-").length > 3 || data(l))
    );
  }

  function mayOpen(url, { said = [], links = [], endpoint = "" } = {}) {
    const u = typeof url === "string" ? parseUrl(url.trim()) : null;
    if (!u)
      return { ok: false, refuse: true, why: "That is not a web address." };
    const no = never(u, endpoint);
    if (no) return { ok: false, refuse: true, why: no };
    const host = hostName(u);
    if (host.split(".").some((l) => l.startsWith("xn--"))) {
      return {
        ok: false,
        why: "The site's name uses letters that can pass for others.",
      };
    }
    if (typedByThem(u, said)) return { ok: true, why: "You typed it." };
    if (isPrivate(host)) {
      return { ok: false, why: "It is on this computer or your own network." };
    }
    // Going there would do something, and a link listed on a page says
    // nothing about whether they want it done.
    if (actsAddress(u)) {
      return { ok: false, why: "Opening it may change something." };
    }
    const key = exactKey(u);
    for (const link of links || []) {
      const seen = parseUrl(link);
      if (seen && exactKey(seen) === key && sameFragment(u, seen)) {
        return { ok: true, why: "It was a link on a page." };
      }
    }
    if (namedFrontPage(u, said))
      return { ok: true, why: "You named the site." };
    return { ok: false, why: "You did not give this address." };
  }

  // Where a tab ended up, which a redirect chooses and nobody judged: "own"
  // for Jatayu itself, "private" for somewhere on this machine or network
  // that neither they named nor it came from.
  function landed(url, { endpoint = "", said = [], from = "" } = {}) {
    const u = typeof url === "string" ? parseUrl(url) : null;
    if (!isWeb(u)) return "";
    if (isOwnApp(u, endpoint)) return "own";
    if (!isPrivate(hostName(u)) || siteOf(url) === siteOf(from)) return "";
    const named = (Array.isArray(said) ? said : []).some((message) =>
      addressesIn(message).some((typed) => bareHost(typed.u) === bareHost(u)),
    );
    return named ? "" : "private";
  }

  // ----- Judging -----------------------------------------------------------

  const RUN = () => ({ verdict: "run" });
  const refuse = (why) => ({ verdict: "refuse", why });

  function ask(card) {
    return {
      verdict: "ask",
      card: { grants: false, element: null, warning: "", lines: [], ...card },
    };
  }

  // Once for each site: a yes to one of these covers the rest there.
  function onSite(state, card) {
    const { site } = card;
    if (site && state.granted && state.granted.has(site)) return RUN();
    return ask({ ...card, grants: Boolean(site) });
  }

  function wrote(site) {
    return (
      "Jatayu wrote this. Check there is nothing here you would not want " +
      `${site || "this site"} to have.`
    );
  }

  const NO_NAME = "It has no name, so there is no telling what it does.";
  const MORE_WORDS = "It says more than can be shown here.";

  // The whole of a label that was cut for display.
  function inFull(el) {
    const words = shown(el.words).value;
    return words ? [{ label: "In full", value: words }] : [];
  }

  function warnings(site, { notOwn, cut, noName }) {
    return [
      notOwn ? wrote(site) : "",
      cut ? "A value is too long to show here in full." : "",
      noName ? NO_NAME : "",
    ]
      .filter(Boolean)
      .join(" ");
  }

  function currentSite(facts, state) {
    return (
      siteOf(str(facts && facts.url)) || str(state.site) || siteOf(state.url)
    );
  }

  // The facts for `ref`, or the reason there are none.
  function factsFor(element, ref) {
    if (!element || typeof element !== "object") return null;
    if (element.element !== ref) return null;
    return element;
  }

  const GONE = "That element is not on the page any more. Look again.";

  function noFacts(facts) {
    return flat(str(facts && facts.error), 300) || GONE;
  }

  function searchForm(form) {
    if (!form || form.search !== true) return false;
    // A search that posts, or whose address reads like a command, is not one
    // to send unasked.
    if (str(form.method).toLowerCase() !== "get") return false;
    const action = parseUrl(str(form.action));
    if (action && (!isWeb(action) || actsAddress(action))) return false;
    return !form.submitLabel || !commits(form.submitLabel);
  }

  // A box that writes to somebody, or takes rich text, is no search box
  // whatever it says it is.
  function forWriting(el) {
    const tag = str(el.tag).toLowerCase();
    const rich = el.editable === true && !["input", "textarea"].includes(tag);
    return (
      rich ||
      [el.name, el.id, el.label, el.placeholder].some((name) =>
        readings(name).some((words) =>
          words.some((w) => WRITING.has(w) || /message|comment|email/.test(w)),
        ),
      )
    );
  }

  // A box outside any form has only its own words to say what it is.
  function namesSearch(el) {
    return (
      el.editable === true &&
      (str(el.name).toLowerCase() === "q" ||
        [el.label, el.placeholder, el.name].some((name) =>
          readings(name).some((words) =>
            words.some((w) => /(?<!re)search/.test(w)),
          ),
        ))
    );
  }

  // `type=search` is the page's own claim, and its form can take it back.
  function searchBox(el) {
    if (forWriting(el) || (el.form && el.form.search !== true)) return false;
    return (
      str(el.type).toLowerCase() === "search" ||
      str(el.role).toLowerCase() === "searchbox" ||
      (el.form ? searchForm(el.form) : namesSearch(el))
    );
  }

  const NOT_TEXT = [
    "button",
    "submit",
    "reset",
    "image",
    "checkbox",
    "radio",
    "file",
  ];

  function judgeClick(call, facts, state) {
    const ref = call.arguments.element;
    if (!facts || facts.ok !== true) return refuse(noFacts(facts));
    const el = factsFor((facts.elements || [])[0], ref);
    if (!el) return refuse(GONE);
    const label = flat(el.label);
    if (el.disabled) return refuse(`${quote(label)} is switched off.`);
    if (str(el.type).toLowerCase() === "file") {
      return refuse(
        "That chooses a file. The person does that themselves; nothing was " +
          "clicked.",
      );
    }

    const site = currentSite(facts, state);
    const href = str(el.href);
    const link = href ? parseUrl(href) : null;
    const scriptLink = Boolean(link) && link.protocol === "javascript:";
    const goes = Boolean(href) && !scriptLink;
    const tag = str(el.tag).toLowerCase();
    // The thing pressed is the link itself, not a button that sits in one.
    const anchor = goes && (tag === "a" || tag === "area") && !el.submits;
    const kind = anchor ? "Link" : "Button";
    const card = {
      kind: "click",
      site,
      title: label
        ? `Click ${quote(label)}`
        : `Click a ${kind.toLowerCase()} with no name`,
      lines: [{ label: kind, value: label || "(no name)" }],
      yes: "Click it",
      element: el.element,
    };
    // What is on it, when that is not what the page calls it. Judged with the
    // name, so that neither can hide the other.
    const face = flat(el.shown);
    if (face) card.lines.push({ label: "It shows", value: face });
    card.lines.push(...inFull(el));
    if (goes) card.lines.push({ label: "Goes to", value: flat(href) });
    const warning = [label ? "" : NO_NAME, el.cut ? MORE_WORDS : ""]
      .filter(Boolean)
      .join(" ");
    const always = () => ask({ ...card, warning });

    if (el.download) return always();
    if (goes) {
      if (!link) return always();
      if (!isWeb(link)) return always();
      const no = never(link, state.endpoint);
      if (no) return refuse(no);
      // Going elsewhere is judged by where, whatever is pressed to get there.
      if (!el.submits && el.samePage !== true) {
        const inward =
          isPrivate(hostName(link)) &&
          siteOf(href) !== site &&
          !typedByThem(link, state.said);
        if (actsAddress(link) || inward) return always();
      }
    }

    // A link with a script or a button's role on it is a button, and one that
    // stays on its page is there for a script or to move about it.
    const onlyLink = anchor && el.script === false;
    if (onlyLink && el.samePage === false) {
      if (!label || commandLink(label) || commandLink(face)) return always();
      return RUN();
    }

    // What cannot all be read cannot be judged.
    if (!label || el.cut === true) return always();
    const type = str(el.type).toLowerCase();
    // Putting the cursor in a box commits nothing, whatever it is called.
    const box =
      el.editable === true &&
      !el.submits &&
      (tag === "input" || tag === "textarea") &&
      !NOT_TEXT.includes(type);
    if (box) return onSite(state, card);

    // "Skip to content" only moves about the page, as a menu button only
    // opens one. A link that stays put and cannot be read may be a command.
    const unread = unreadable(label) || unreadable(face);
    const opens =
      el.opens === true || (onlyLink && el.samePage === true && !unread);
    const submits =
      el.submits === true ||
      (el.submits !== false &&
        Boolean(el.form) &&
        (tag === "button" || type === "submit" || type === "image"));
    // A question under a disclosure and a row of a list say what is in them,
    // not what pressing them does, so only a command on them counts.
    const row =
      tag === "tr" ||
      ["row", "gridcell", "option"].includes(str(el.role).toLowerCase());
    const opening = el.opens === true && !submits;
    const acts = (text) =>
      opening
        ? opensAndActs(el, text)
        : row && !submits
          ? commandLink(text)
          : Boolean(consequence(text));
    if (acts(label) || acts(face) || acts(el.words) || (unread && !opens)) {
      return always();
    }
    if (submits) {
      return searchForm(el.form) ? onSite(state, card) : always();
    }
    if (opens) return RUN();
    return onSite(state, card);
  }

  function judgeFill(call, facts, state) {
    const { fields, submit } = call.arguments;
    if (!Array.isArray(fields) || !fields.length) {
      return refuse("There are no fields to fill in.");
    }
    if (fields.length > MAX_FIELDS) {
      return refuse(`Fill in at most ${MAX_FIELDS} fields at a time.`);
    }
    if (!facts || facts.ok !== true) return refuse(noFacts(facts));
    const site = currentSite(facts, state);

    const lines = [];
    const seen = [];
    const found = { notOwn: false, cut: false, noName: false };
    let every = false;
    let allSearch = true;
    let searchForms = true;

    for (let i = 0; i < fields.length; i++) {
      const field = fields[i] || {};
      const el = factsFor((facts.elements || [])[i], field.element);
      if (!el) return refuse(GONE);
      const label = flat(el.label);
      const named = label ? quote(label) : "a field with no name";
      const given = ["text", "choice", "checked"].filter(
        (k) => field[k] !== undefined && field[k] !== null,
      );
      const [what] = given;
      const value = field[what];
      if (
        given.length !== 1 ||
        typeof value !== (what === "checked" ? "boolean" : "string")
      ) {
        return refuse(
          `Give ${named} one of text, choice or checked. Nothing was filled ` +
            "in.",
        );
      }
      const hidden = secret(el);
      if (hidden) {
        return refuse(
          `${named} is ${hidden}. The person types that themselves; nothing ` +
            "was filled in.",
        );
      }
      if (el.disabled) {
        return refuse(`${named} is switched off. Nothing was filled in.`);
      }
      // A list the page draws itself can only be worked by clicking it.
      const list =
        str(el.tag).toLowerCase() === "select" ||
        str(el.type).toLowerCase() === "radio";
      if (what === "choice" && el.editable !== true && !list) {
        return refuse(
          `${named} is not a list that can be set directly. Open it with ` +
            "tab_click, then click the choice.",
        );
      }
      if (what === "text" && el.editable !== true) {
        return refuse(`${named} cannot be typed into. Nothing was filled in.`);
      }

      if (!label) {
        every = true;
        found.noName = true;
      }
      const line = { label: label || "(no name)", value: "" };
      if (what === "checked") {
        const word = (v) => (v ? "Ticked" : "Not ticked");
        line.value = word(value);
        if (typeof el.checked === "boolean" && el.checked !== value) {
          line.was = word(el.checked);
        }
        allSearch = false;
        if (commits(label) || consequence(el.words)) every = true;
      } else {
        const offered =
          what === "choice" &&
          Array.isArray(el.choices) &&
          el.choices.includes(value);
        // The page's own choice is its own to write; anything else is looked
        // over, whoever wrote it.
        if (!offered && unseen(value)) {
          return refuse(
            `The text for ${named} has characters nobody can see in it. ` +
              "Nothing was filled in.",
          );
        }
        if (!offered && !ownWords(value, state.said)) {
          every = true;
          found.notOwn = true;
        }
        const out = shown(value);
        line.value = out.value;
        if (out.cut) {
          every = true;
          found.cut = true;
        }
        const was = shown(el.value).value;
        if (was && was !== out.value) line.was = was;
        if (what === "choice") {
          allSearch = false;
          if (commits(label) || consequence(value) || consequence(el.words)) {
            every = true;
          }
        }
      }
      if (el.cut === true) every = true;
      lines.push(line, ...inFull(el));
      seen.push(el);
      if (!searchBox(el)) allSearch = false;
      // Enter in a search box outside any form searches.
      if (forWriting(el) || !(el.form ? searchForm(el.form) : searchBox(el))) {
        searchForms = false;
      }
    }
    const what =
      seen.length === 1
        ? `Fill in ${quote(lines[0].label)}`
        : `Fill in ${seen.length} fields`;

    let pressed = "";
    if (submit) {
      const button = facts.submit || null;
      // Switched off is no reason to stop here: many a button wakes when the
      // form is filled, and one that does not is not pressed.
      if (button) {
        const label = flat(button.label);
        pressed = label ? quote(label) : "a button with no name";
        if (!label) {
          every = true;
          found.noName = true;
        } else if (
          commits(label) ||
          commits(flat(button.shown)) ||
          consequence(button.words) ||
          button.cut === true
        ) {
          every = true;
        }
        lines.push(...inFull(button));
        if (button.form && !searchForm(button.form)) searchForms = false;
      } else {
        pressed = "Enter";
        if (seen.some((el) => el.form && commits(el.form.submitLabel || ""))) {
          every = true;
        }
      }
      if (!searchForms) every = true;
    }

    const card = {
      kind: "fill",
      site,
      title: submit ? `${what} and press ${pressed}` : what,
      lines,
      yes: submit ? "Fill in and press" : "Fill it in",
      element: seen[0].element,
    };
    if (every) return ask({ ...card, warning: warnings(site, found) });
    if (allSearch && (!submit || searchForms)) return RUN();
    return onSite(state, card);
  }

  function judgeOpen(call, state) {
    const url = str(call.arguments.url).trim();
    const may = mayOpen(url, {
      said: state.said,
      links: state.links,
      endpoint: state.endpoint,
    });
    if (may.ok) return RUN();
    if (may.refuse) return refuse(may.why);
    const u = parseUrl(url);
    const site = siteOf(u.href);
    // The address as it will really be asked for, which is how a look-alike
    // name or a hidden character shows itself.
    const out = shown(u.href);
    const notOwn = carriesData(u);
    return ask({
      kind: "open",
      site,
      title: `Open ${flat(site, MAX_QUOTED)}`,
      lines: [{ label: "Address", value: out.value }],
      yes: "Open it",
      warning: warnings(site, { notOwn, cut: out.cut }),
    });
  }

  // Every value in a page tool's input, with where it is. `strange` is a name
  // the tool never declared and they never said: a name can carry a message
  // as well as a value can.
  function leaves(value, schema, said, path, depth, out) {
    if (out.length > MAX_LEAVES || depth > MAX_DEPTH) {
      out.tooMuch = true;
      return;
    }
    if (value !== null && typeof value === "object") {
      const list = Array.isArray(value);
      const keys = Object.keys(value);
      if (!keys.length && path) {
        out.push({ path, text: list ? "[]" : "{}", own: true, bare: true });
      }
      for (const key of keys) {
        const properties = (schema && schema.properties) || {};
        const declared =
          list || Object.prototype.hasOwnProperty.call(properties, key);
        const inner = list ? schema && schema.items : properties[key];
        const where = list ? `${path}[${key}]` : path ? `${path}.${key}` : key;
        // A name goes to the tool as a value does, and is shown as it is.
        if (!list && (flat(key) !== key || unseen(key))) out.hidden = true;
        if (!declared && !ownWords(key, said)) out.strange = true;
        leaves(value[key], inner, said, where, depth + 1, out);
      }
      return;
    }
    const text = String(value);
    const own =
      typeof value === "string" || typeof value === "number"
        ? ownWords(text, said)
        : true;
    // Neither words nor a number: a choice Jatayu made.
    const bare = text === "" || value === null || typeof value === "boolean";
    out.push({ path, text, own, bare });
  }

  function judgeTool(call, state) {
    const name = str(call.arguments.name);
    const tool = (state.pageTools || []).find((t) => t && t.name === name);
    if (!name || !tool) return refuse("The page offers no tool by that name.");
    const input = call.arguments.input ?? {};
    if (typeof input !== "object" || Array.isArray(input)) {
      return refuse("A page tool's input is an object.");
    }
    let schema = tool.inputSchema;
    if (typeof schema === "string") {
      try {
        schema = JSON.parse(schema);
      } catch {
        schema = null;
      }
    }
    const out = [];
    leaves(input, schema, state.said, "", 0, out);
    if (out.tooMuch) {
      return refuse("That is too much input to show the person on a card.");
    }
    if (out.hidden) {
      return refuse("One of the names in the input cannot be shown.");
    }
    // A yes or no or two is how a search is narrowed; more of them spell.
    const notOwn =
      Boolean(out.strange) ||
      out.some((l) => !l.own) ||
      out.filter((l) => l.bare).length > 2;
    if (out.some((l) => unseen(l.text))) {
      return refuse("The input has characters nobody can see in it.");
    }
    // The page's claims: `readOnly` is believed only for their own words, and
    // a name that commits to something is not believed at all.
    const reads =
      tool.readOnly === true &&
      tool.consequential === false &&
      !consequence(tool.name) &&
      !consequence(tool.title || "");
    if (reads && !notOwn) return RUN();

    const site = currentSite(null, state);
    let cut = false;
    const lines = [];
    const says = flat(tool.description || tool.title || "");
    if (says) lines.push({ label: "In the site's own words", value: says });
    for (const leaf of out) {
      const value = shown(leaf.text);
      cut = cut || value.cut;
      // Each name in it has passed; the whole path is not cut.
      lines.push({ label: flat(leaf.path, MAX_VALUE), value: value.value });
    }
    return ask({
      kind: "tool",
      site,
      title: `Use the page's tool ${quote(name)}`,
      lines,
      yes: "Use it",
      warning: warnings(site, { notOwn, cut }),
    });
  }

  function judge(call, facts, state) {
    const known = state || {};
    const args = (call && call.arguments) || {};
    const asked = { tool: call && call.tool, arguments: args };
    switch (asked.tool) {
      case "tab_look":
      case "tab_scroll":
      case "tab_back":
        return RUN();
      case "tab_open":
        return judgeOpen(asked, known);
      case "tab_click":
        return judgeClick(asked, facts, known);
      case "tab_fill":
        return judgeFill(asked, facts, known);
      case "tab_use_page_tool":
        return judgeTool(asked, known);
      default:
        return refuse("That is not something that can be done in the tab.");
    }
  }

  // ----- Saying what was done ----------------------------------------------

  function done(call, facts, extra) {
    const args = (call && call.arguments) || {};
    const elements = (facts && facts.elements) || [];
    const label = flat(elements[0] && elements[0].label, MAX_QUOTED);
    const newTab = extra && extra.newTab ? " It opened in a new tab." : "";
    switch (call && call.tool) {
      case "tab_click":
        return (
          (label
            ? `Clicked ${quote(label)}.`
            : "Clicked something with no name.") + newTab
        );
      case "tab_fill": {
        const count = Array.isArray(args.fields) ? args.fields.length : 0;
        let line =
          count === 1 && label
            ? `Filled in ${quote(label)}`
            : `Filled in ${count === 1 ? "1 field" : `${count} fields`}`;
        if (args.submit) {
          const button = facts && facts.submit;
          const name = flat(button && button.label, MAX_QUOTED);
          line += name
            ? ` and pressed ${quote(name)}`
            : button
              ? " and pressed its button"
              : " and pressed Enter";
        }
        return `${line}.${newTab}`;
      }
      case "tab_open": {
        // Where it ended up, if the driver says: an address can send you on.
        const landed = str(extra && extra.site) || siteOf(str(args.url).trim());
        const site = flat(landed, MAX_QUOTED);
        const where = extra && extra.newTab ? " in a new tab" : "";
        return `Opened ${site || "the page"}${where}.`;
      }
      case "tab_back":
        return "Went back.";
      case "tab_look":
        return "Read the page.";
      case "tab_scroll":
        if (args.element) {
          return label ? `Scrolled to ${quote(label)}.` : "Scrolled the page.";
        }
        return (
          {
            down: "Scrolled down.",
            up: "Scrolled up.",
            top: "Scrolled to the top.",
            bottom: "Scrolled to the bottom.",
          }[args.to] || "Scrolled the page."
        );
      case "tab_use_page_tool":
        return `Used the page's tool ${quote(args.name)}.`;
      default:
        return "Did nothing.";
    }
  }

  return {
    secret,
    consequence,
    commits,
    ownWords,
    mayOpen,
    landed,
    // For reader.js, which opens an address outside a tab's turn.
    actsAddress: (url) => {
      const u = parseUrl(url);
      return !!u && actsAddress(u);
    },
    judge,
    done,
    siteOf,
  };
});
