# Install Archanum on a Kindle Scribe

Archanum is one program on the Kindle and one bridge on your computer. The Kindle draws and takes your pen; the bridge talks to your agent. No model key is ever stored on the Kindle.

## What you need

- A **jailbroken Kindle Scribe** that can start shell scripts from its library. Jailbreaking is not covered here. It can void the warranty, and an update from Amazon can undo it.
- A computer in your home network that runs [Hermes Agent](https://github.com/NousResearch/hermes-agent) or [Modesty](https://github.com/lEWFkRAD/modesty), with Node.js 20 or newer.
- KOReader is optional. Archanum opens it for ordinary books.

Archanum has been used on one Kindle Scribe so far. Keep your notes backed up and tell us what happens on yours.

## 1. Start the bridge

Follow [Run it](../README.md#run-it) in the README. For Archanum the bridge needs a remote key:

```bash
export DIARY_REMOTE_KEY="$(openssl rand -hex 32)"
npm start
```

Keep the key. You type it into the Kindle once.

## 2. Copy Archanum to the Kindle

Download `archanum-kindle-scribe-….zip` from the [releases](https://github.com/lEWFkRAD/hermes-agents-guide-to-the-galaxy/releases), check it against its `.sha256` file, and unpack it. Connect the Kindle by USB and copy both folders to its top level. The `documents` folder is already there; add the file to it.

```text
hermes-shell/hermes-shell     the program
documents/HermesOS.sh         the entry in your library
```

Unplug the Kindle and tap **Archanum** in the library.

## 3. Connect the two

On the Kindle open **Settings**:

1. **Primary Bridge:** the address of your computer, for example `http://192.168.1.20:8791`.
2. **Remote Key:** the key from step 1.
3. **Bridge Status:** tap **Test Now**.

To leave Archanum, tap **Kindle Home** in Settings. The normal Kindle comes back.

## What needs what

| Feature | Needs |
| --- | --- |
| Paper, the Desk, Today, Sheets, Reader | The bridge and your agent |
| Search in your handwriting, Draw and Guess, new topics in Word Search | A local model that can see, set as `DIARY_DIRECT_OCR_ENDPOINT` and `DIARY_DIRECT_OCR_MODEL` |
| Art proofs and changing a circled spot | A picture service with OpenAI-style image routes, set as `DIARY_PICTURES_URL`. It has to take a sketch and a mask |
| Story Adventure | The local model above, the picture service, and [Novel-OS](https://github.com/mrigankad/Novel-OS) (AGPL-3.0, installed separately) in the folder `DIARY_NOVEL_OS_HOME` |
| Chess, sudoku, solitaire and most other games | Nothing. They run on the Kindle |

Leave out what you do not have. The rest keeps working.

## Hermes, Modesty and other agents

The button at the top of Home switches agents. It lists what the bridge finds in the fleet settings of your Hermes `config.yaml`: every `agent-<name>` entry under `mcp_servers`, with its address and key. Any agent with an OpenAI-style `/v1/chat/completions` address works, Modesty included.

## Your pages

Pages live on the Kindle. With a bridge set up, a copy goes to your computer, where the handwriting is read for the search. **Air-Gap** in Settings stops all network traffic; notes you send meanwhile wait in the Outbox.

The start script opens two ports on the Kindle: 2222 for KOReader's SSH server, if you have it, and 8799 for remote control, which asks for the remote key. Use Archanum in networks you trust.

## Take it off again

Your pages are in the folder `hermes-shell/drafts` on the Kindle, so copy that first if you want to keep them. Then delete the `hermes-shell` folder and `documents/HermesOS.sh`.
