# recipient-guard

**English summary.** A Soroban policy contract for OpenZeppelin smart accounts on Stellar (`stellar-accounts = "=0.8.0"`, `soroban-sdk = "=28.0.0"`). Attached to a `CallContract(token)` context rule, it lets an AI agent call only `transfer` on that token, and only to recipients on the rule's allowlist. A recipient added later becomes payable only after a delay (`delay_ledgers`); removals take effect immediately. Status: in development, testnet only, not audited. Built with AI assistance (Claude Code); see CLAUDE.md for the workflow. The rest of the documentation (this README, SPEC.md, NOTES.md) is in Dutch; THREAT-MODEL.md, AUDIT-FINDINGS-MAP.md, AGENTS.md and the READMEs in scripts/testnet/ and tools/guard-check/ are in English. License: MIT.

---

Een Soroban policy-contract voor OpenZeppelin smart accounts op Stellar (`stellar-accounts = "=0.8.0"`, `soroban-sdk = "=28.0.0"`).

Je hangt de policy aan een context rule van het type `CallContract(token)`. Onder die rule tekent een AI-agent. De agent mag met die rule maar één ding doen: `transfer` aanroepen op dat token, naar een ontvanger die op de allowlist van die rule staat.

- Een ontvanger moet **exact** matchen: adres én sub-nummer (muxed id).
- De eigenaar kan later een ontvanger toevoegen. Die wordt pas actief na een wachttijd (`delay_ledgers`). Binnen die tijd kan de eigenaar de toevoeging weer verwijderen.
- `approve`, `transfer_from`, `burn` en andere tokens worden geweigerd. Een bedrag van 0 of lager ook.
- Er is geen plafond. Wil je het bedrag beperken, zet dan ook OZ `spending_limit` op dezelfde rule.

Het volledige gedrag, de foutcodes en de testlijst staan in [SPEC.md](SPEC.md).

## Status

**In ontwikkeling. Niet geaudit. Niet gebruiken op mainnet of met echte fondsen, alleen op testnet.**

De logica is geschreven en `cargo test` slaagt: 166 tests, waarvan 136 unittests (laag U) en 30 integratietests met een echte OpenZeppelin smart account (laag I, `contracts/recipient-guard/src/test/integration/`). Het contract is ook op testnet getest met een echte smart account (NOTES.md §12.10-§12.12).

## Harde eisen aan de integrator

Deze tekst komt letterlijk uit [SPEC.md](SPEC.md) §2. Verwijzingen zoals §, T-nummers en NOTES slaan op SPEC.md en NOTES.md.

**Voorwaarde:** dit klopt alleen als de agentsleutel in **geen enkele andere rule** van de account zit, ook niet in een `Default`-rule. De policy kan dat niet zelf controleren, dus de integrator moet het garanderen (NOTES "Gevolgen" #8).

recipient-guard kan de configuratie van de account niet zien. Deze eisen moet de integrator daarom zelf waarmaken.

1. **Rules die recipient-guard bereiken zijn strenger dan de agent-rule** (OZ v0.7.0, trust assumptions p.9-10; NOTES §12.2).
   - Het gaat om elke rule van het type `CallContract(<recipient-guard>)` en elke `Default`-rule. De account matcht alleen het contractadres, niet de functie. Zo'n rule geeft dus toegang tot **alle** functies van recipient-guard met `require_auth`.
   - Zo'n rule bevat alleen eigenaar-signers en is minstens zo streng als de admin-rule. De agentsleutel zit er nooit in.
   - Waarom dat hard is: met de agentsleutel in zo'n rule kan de agent `add_recipient` doen, maar ook `uninstall(R)` en daarna `install(R, [eigen adres])` direct op recipient-guard aanroepen. `install` en `uninstall` vertrouwen het meegegeven `ContextRule`. De nieuwe startlijst is meteen actief: **de wachttijd valt helemaal weg** (T42).
   - Niet bereikbaar via zo'n rule: beheerfuncties van de account zelf (`add_context_rule`, `remove_policy`). Die contexts staan op het account-adres.
2. **De agentsleutel zit alleen in de agent-rule.** Niet in een `Default`-rule, niet in een rule op de account zelf, niet in een rule op recipient-guard (zie de voorwaarde hierboven).
3. **De agent-signer is een `External` ed25519-sleutel, geen `Delegated`-adres** (OZ v0.8.0 CR-01). Een `Delegated`-signer die zelf de directe aanroeper is, slaagt zonder handtekening. stellar-accounts 0.8.0 weigert de gewone gevallen met `DelegatedSignerIsContextContract`, maar niet een account dat via CAP-71 `delegate_auth` terug delegeert. Dan krijgt `enforce` een niet-lege signerset zonder echte handtekening, en helpt `NoSigners` niet.
4. **Elke signer in de agent-rule mag betalen** (OZ v0.5.0 M-05). recipient-guard pint geen bepaalde signer en hoort niet van signer-wijzigingen op de rule. Een signer die de eigenaar later aan de agent-rule toevoegt, heeft meteen dezelfde betaalrechten (T08).
5. **recipient-guard staat nooit op een admin-rule.** `install` weigert een rule op de account zelf of op recipient-guard (§3.4). Op zo'n rule zou `enforce` elke context weigeren, want geen enkele functie daar heet `transfer`. Als dat de enige admin-rule is, zit het account op slot (OZ v0.8.0 trust assumptions p.10-11).
6. **Na `remove_policy(recipient-guard)` valt de agent-rule terug op de gewone signer-controle** (OZ v0.5.0 H-03). De agent kan dan elk adres betalen en `approve` doen op het token (T44). Wil de eigenaar de policy weghalen, dan haalt hij in dezelfde transactie de agent-rule of de agentsleutel weg.

## Bouwen en testen

```
stellar contract build
cargo test
```

Layout en deploy staan in [AGENTS.md](AGENTS.md).
