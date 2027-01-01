---
title: AI providers and models
about: Choose who runs the AI, which model does what, and what it costs.
group: What Jatayu does for you
settings: models, ai
order: 8
related: assistant, privacy, voice, troubleshooting
words: model, llm, openai, anthropic, claude, gemini, google, openrouter, ollama, lm studio, gpt, api key, token, price, cost, billing, subscription, offline, local ai
---

Assistant runs on an AI model: either at a company you choose and pay directly, or on your own computer. Everything else in Jatayu works without one. You set this up in [Settings → Models](settings:models).

## Choosing a provider

- **OpenRouter** is the quickest. Choose **Connect OpenRouter**, sign in in your browser and add a few dollars of credit. There is no key to copy. Jatayu asks OpenRouter to use only providers that say they do not collect your data. Speech through OpenRouter doesn’t carry that request.
- **OpenAI**, **Google** and **Anthropic** need an API key. Anthropic can’t do speech or pictures.
- **Ollama** and **LM Studio** run models on your computer.
- Another server that works like OpenAI’s: enter its **Server address**, under **Advanced**.

From a phone, a browser or a connection that may not change where data goes, [Settings → Models](settings:models) shows providers and keys, but you can edit only model names, voices and pronunciations. Change the rest on the computer that holds your vault, or one connected for Jatayu to use. On a shared server, a phone or browser can too, after your password.

## If OpenRouter can’t verify your browser

OpenRouter checks that the sign-in page is open in a browser it trusts, and sometimes refuses the one inside Jatayu. After you choose **Connect OpenRouter**, there are two other ways:

- **Sign in with your own browser.** Sign in there, copy the code OpenRouter shows, paste it into **Code from OpenRouter** and choose **Connect**. The code works for 10 minutes.
- **Use an API key instead.** Make a key at [openrouter.ai/keys](https://openrouter.ai/keys), paste it into **API key** and choose **Connect**.

## What an API key is

An API key is a password from your AI provider that lets Jatayu use it. You make one on the provider’s website and paste it into **API key**. It is stored encrypted in your vault.

A ChatGPT or Claude subscription doesn’t include an API key. The two are billed separately. With a key you pay for what you use.

## Which model does what

Under **Language**, set up **Everyday** first. The others are optional.

| Model    | What it does                                           | If it’s off                             |
| -------- | ------------------------------------------------------ | --------------------------------------- |
| Deep     | Long research, the weekly brief and the nightly review | Everyday does it                        |
| Everyday | Chats, routines, meeting notes, mail writing           | Assistant can’t run                     |
| Fast     | Quick help as you type, sorting mail                   | That help doesn’t happen                |
| Sorting  | Files mail into your own categories                    | Fast sorts into the standard categories |

**Sorting** has its own tab. The **Voice mode** model, under **Language**, answers when you talk. **Speech**, **Voice** and **Image** turn speech into text, give Jatayu a voice and make pictures.

A smarter model costs more for each answer. **Thinking time** also adds to the cost.

## Turning single features on

[Settings → AI features](settings:ai) has one switch for each thing AI does inside an app, and says what each one sends. **As you work** helpers use your Fast model and work even with Assistant off.

## Models on your own computer

What you ask then stays on your computer. It costs nothing to run, and is slower and usually less capable.

For language:

1. Install Ollama or LM Studio and download a model in it.
2. In [Settings → Models](settings:models), choose it as the **Provider** for **Everyday**.
3. Enter the **Model name** and choose **Save**.

For speech, voice, pictures and sorting, turn on the model on its tab, choose the option that runs on this computer, and download it there. Speech also needs the **Speech kit** download. **Speech and voice together**, under **Speech**, picks both for you: TinyASR and Phonon for any computer, or Cohere Transcribe with Chatterbox Turbo or Maya2 for a graphics card. See [choosing your models](help:voice#choosing-your-models). For a voice in another language, choose Zonos3-mini, or Maya2 for an Indian one.

Mail sorting, the Qwen3-ASR and Cohere speech models and the Chatterbox Turbo, Zonos3-mini, Caramel-2 and Maya2 voices use the graphics card on Windows, Linux and a Mac with an Apple chip, when the card has room. Otherwise they use the processor. The other speech models and voices always use the processor, and so do pictures on Windows.

### For your other programs

The speech, voice, sorting and image models you download can also answer other programs on your computer, so they are not loaded twice.

1. In [Settings → Models](settings:models), on any tab but **Language**, find **Where models run**.
2. Turn on **Let other programs use them**.
3. Copy the **Address** and the **Key** into the other program, where it asks for an OpenAI address and key.

Only programs on your computer with the key can use them, while Jatayu is running. They never see your vault. A program that asks for a model you don’t have gets the one Jatayu uses. To stop one program, choose **Make a new key** and give the new one to the others.

### On a model server

A model server is another computer, or a container on this one, that runs those models for Jatayu: a computer with a better graphics card, for example. Under **Where models run**, choose **On a model server**, enter its address and key, and choose **Use this server**. Downloads on the Models page then happen there, and Jatayu runs none of them itself. If the server is off, Jatayu says so and waits for you. To go back, choose **In Jatayu**. How to start one is in the README, under “The model server”.

### A language model on another computer at home

Put its address under **Server address**, such as `http://192.168.1.20:11434/v1` or `http://nas.local:11434/v1`. No API key is needed unless that server asks for one. Over `http://`, what you send is not encrypted on the way, so this works only for addresses on your home network; anywhere else needs `https://`. On a household server, ask the administrator to allow the address.

## When credit runs out

With OpenRouter, a chat says “Your OpenRouter account has no credit” and offers **Open Models**. Chats, briefs, routines and other AI help stop working until you add credit. Your apps keep working.

1. Open [Settings → Models](settings:models).
2. Check **Credit left**.
3. Choose **Add credit**.
4. Ask again, or use **Run now** or **Make one now** for what was missed.

With another provider, add credit on its website, then try again. A chat may say “Your AI provider says this account is out of credit”. A new OpenAI account with no billing set up says the same.

## Questions

**What does it cost?**
You pay for what you use, to your provider. Chatting now and then costs little. Research, long routines and nightly reviews cost more. A few dollars of credit is enough to try it.

**Can Jatayu read what I send?**
Jatayu has no server in between. Your computer sends it to the provider you chose. See [what leaves your computer](help:privacy#what-leaves-your-computer).

**I changed provider and mail stopped sorting. Why?**
Each account asks you to check **I understand** again. Find it in [Settings → Accounts](settings:accounts).

**I use my server’s AI. Where does my mail go?**
To the addresses your administrator set, and the box you check for each account names them as your server’s AI. If the administrator moves a model, Jatayu asks you again.

**The provider says it doesn’t have this model.**
Check the **Model name** against the provider’s own list.
