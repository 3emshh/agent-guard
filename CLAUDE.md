# Agent Guard

Soroban policy-contract (`recipient-guard`) voor OpenZeppelin smart accounts op Stellar.
Het laat een AI-agent alleen betalen aan vooraf goedgekeurde ontvangers.

Layout, build-, test- en deploydetails: zie [AGENTS.md](AGENTS.md). Spreekt AGENTS.md dit bestand tegen, dan wint CLAUDE.md.

## Commando's
- `stellar contract build`
- `cargo test`

## Vaste regels
- Nooit `.env`, `.env.local`, `.dev.vars` of `config.js` openen, tonen of committen.
- Geen `git push --force`, geen history herschrijven, niets verwijderen zonder te vragen.
- We werken in PowerShell op Windows: paden altijd quoten. De `\`-regelafbreking in AGENTS.md is sh; gebruik in PowerShell een backtick of één regel.
- Nog geen mainnet en nog geen echte fondsen. Alleen testnet.

## Werkwijze
- Eerst een plan, dan code.
- Eerst falende tests schrijven.
- Altijd de testoutput tonen.
- Nooit tests verzwakken om ze te laten slagen.

## Open punten
- `soroban-sdk = "=28.0.0"` (workspace) en `stellar-accounts = "=0.8.0"` (recipient-guard) zijn gepind.
  Pas upgraden als OpenZeppelin een `stellar-accounts`-versie voor SDK 30 uitbrengt (zie OZ#995). Reden: NOTES.md, "Beslissingen".
