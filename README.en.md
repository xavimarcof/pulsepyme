<p align="center"><img src="docs/imagenes/marca.svg" alt="" width="72"></p>
<h1 align="center">PulsePyme</h1>
<p align="center"><b>The CRM with AI that helps a small business compete with a big one.</b></p>
<p align="center">
  <a href="https://github.com/xavimarcof/pulsepyme/releases/latest"><img src="https://img.shields.io/github/v/release/xavimarcof/pulsepyme?label=version&color=0b6e4f" alt="Latest version"></a>
  <a href="https://github.com/xavimarcof/pulsepyme/actions/workflows/pruebas.yml"><img src="https://img.shields.io/github/actions/workflow/status/xavimarcof/pulsepyme/pruebas.yml?branch=main&label=tests" alt="Tests"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-0b6e4f" alt="AGPL-3.0 license"></a>
</p>
<p align="center"><a href="README.md">Español</a> · <a href="docs/instalar.md">Install</a> · <a href="docs/README.md">Documentation</a> · <a href="CONTRIBUTING.md">Contributing</a></p>

> [!IMPORTANT]
> **PulsePyme is only available in Spanish for now**: the interface, the manual and the rest of the documentation. This page is the only one in English. [Help with translating it](CONTRIBUTING.md#traducir) is very welcome.

![The home screen, with what has been invoiced, what is outstanding and what needs attention today](docs/imagenes/inicio.webp)

**Businesses with fewer resources should be able to compete using AI too.** That is what PulsePyme is for: it's free, it installs in a minute and it's truly yours.

It brings customers, quotes, contracts, projects, payments and email together in one place, on your own machine. You choose the AI, and it works without any too.

## Try it now

On a Mac or on Linux, paste this into a terminal:

```bash
curl -fsSL https://raw.githubusercontent.com/xavimarcof/pulsepyme/main/instalar.sh | bash
```

It asks what you want it for, gets it running and gives you a link. Open it and start with a made-up company, to play around, or with your own. On Windows it takes [two lines in PowerShell](docs/instalar.md#windows).

The same command sets it up on a server, with your domain and https. **You don't need to know about servers**, and if you don't have a domain, the IP address will do.

## AI on your terms

Connect one in a minute with your own key, or run a model on your own machine and send nothing out. If a provider runs out of credit, the next one answers. And there is always a spending cap: the CRM is free, and you pay the AI provider for what you use.

<p align="center"><img src="docs/imagenes/ia.webp" alt="The AI providers you can connect"></p>

It answers questions about your customers, drafts replies and quotes, reads incoming email and suggests what to do. **It never sends, signs or invoices on its own**: it proposes, and you confirm. You can also use PulsePyme from Claude, ChatGPT or another app, through [MCP](docs/conectores.md).

## It adapts to whoever is using it

The first time you log in, you choose how much you want to see. You can change it whenever you like:

| | |
|---|---|
| **Sencillo** (simple) | The everyday things and little else. It explains the jargon and walks you through each step |
| **Intermedio** (intermediate) | The whole CRM, with help where it's needed |
| **Experto** (expert) | No explanations, with agents, connectors, limits and permissions in plain sight |

![The three levels](docs/imagenes/niveles.webp)

## What it does

- **Sell.** Customer records with their full history, opportunities, a pipeline board, a calendar and notifications on your phone.
- **Quotes in one step.** Built from your own rates, emailed as a PDF, and you can see whether the message got there. Once accepted, a quote opens its project.
- **Contracts.** Created from the accepted quote and signed on your screen or through a link.
- **Get paid.** Due dates, part payments and what you're owed, at a glance.
- **Real email.** Gmail, Outlook, Hostinger, IONOS or any IMAP mailbox: inbox, threads, templates, rules and scheduled sending, right next to each customer's record.
- **Bring what you already have.** Excel or CSV, with the columns in any order. It works out what's what, shows you what it's about to do, and you can undo it.
- **Teams.** Everyone sees what they should: by section, by team or only their own customers. People from outside too, such as your accountant, with access to nothing but their part.

<p align="center">
  <img src="docs/imagenes/correo.webp" alt="The inbox, with several mailboxes and what needs an answer" width="74%">
  <img src="docs/imagenes/movil.webp" alt="The home screen on a phone" width="22%">
</p>

## Truly yours

- **A single program.** No database, no web server, no ten containers. It starts in a second and fits in 100 MB of memory.
- **Nothing leaves unless you connect it.** No analytics, no accounts anywhere, no paywalls.
- **Backups every night**, encrypted and verified, in an open format you can read without PulsePyme.
- **Secure out of the box.** Two-step verification, automatic https, and the process that keeps your data has no internet access. [How it's built](docs/seguridad.md).

## What it doesn't do

Better to know beforehand:

- **It doesn't issue invoices.** It prepares the draft with all the details and keeps track of the ones you issue with your invoicing software, which is what complies with the Spanish tax authority.
- **It's in Spanish**, and designed around how business is done in Spain: NIF tax numbers, IVA (VAT) and euros. Everything else is still to be translated, and [any help is welcome](CONTRIBUTING.md#traducir).
- **It's for small teams.** It has been tested with dozens of people and tens of thousands of records, not with thousands of people.
- **It's a beta.** It works and has thousands of automated checks behind it, but few people have used it yet. Take the part about backups seriously, and if something breaks, [tell us](https://github.com/xavimarcof/pulsepyme/issues/new/choose).

## Documentation

All of it in Spanish, for now.

- **[Install](docs/instalar.md)** on your computer, on a server or alongside what you already run · [Configuration](docs/configuracion.md) · [Backups](docs/copias.md)
- **[Manual](manual/)**: how to do each thing. It's what the built-in assistant knows, so you can also just ask it.
- **[Security](docs/seguridad.md)** · [Architecture](docs/arquitectura.md) · [Connectors](docs/conectores.md)

## Contributing

Reporting a bug or sharing an idea already goes a long way. If you code, it's written in Rust, with no JavaScript to build, and [CONTRIBUTING.md](CONTRIBUTING.md) takes you from zero to your first change. Please report security issues [in private](SECURITY.md).

## License

[AGPL-3.0](LICENSE). Use it, change it and share it, in your company too, and charge for installing it if you like. If you offer it as a service with changes of your own, you have to share those changes.

The PulsePyme name and the P icon are not covered by that license: [what you can do with them](MARCA.md) (in Spanish). In short, a modified version you publish needs its own name and icon.

Other companies' names and logos belong to them, and are shown only so that you can recognise each service: [where each one comes from](docs/logotipos.md).
