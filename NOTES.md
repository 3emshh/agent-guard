# NOTES: OpenZeppelin smart accounts op Stellar

Onderzoek van 2026-11-29, gedaan voordat we aan `recipient-guard` bouwen. Hier staat geen ontwerp in, alleen wat de broncode en documentatie zeggen.

## Bronnen en notatie

- Referentie-clone: `C:\Users\beldi\Desktop\Belvi\APPS\_referentie\stellar-contracts` (buiten deze repo).
- **`@v0.8.0:pad:regel`** betekent: bestand in de clone op tag `v0.8.0`, commit `ddc327eb92d63709436da3a8455f641c2d5476c5` (2026-10-20, "Release prep v0.8.0 (#950)"). De clone staat op deze tag uitgecheckt.
- **`@main:pad`** betekent: `origin/main` op commit `555ecf2dcc498985301dee0a0c7cb03e0a5b8a6e` (2026-11-27, "Smart Accounts: add social recovery policy (#993)").
- **`sdk29:pad:regel`** betekent: `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/soroban-sdk-29.0.1/src/`, de SDK-broncode die onze build al gebruikt.
- GitHub-items staan als `OZ#nnn` = `https://github.com/OpenZeppelin/stellar-contracts/issues/nnn` (of `/pull/nnn`).

---

## 1. Release en stand van main

- Laatste release: **v0.8.0**, gepubliceerd 2026-10-20 (`gh release list`). Op dezelfde dag kwam ook v0.7.3 uit, als patch op de 0.7-lijn.
- Prereleases: v0.8.0-rc.1, rc.2, rc.3 (juni 2026).
- Op crates.io is `stellar-accounts` 0.8.0 de nieuwste versie (2026-10-20). Daarvoor: 0.7.3, 0.7.2, 0.7.1, 0.7.0, 0.6.0 en 0.5.0 (crates.io API).
- `main` loopt 18 commits voor op v0.8.0. Commits die `packages/accounts` raken (`git log v0.8.0..origin/main -- packages/accounts`):
  - `edb3a79` 2026-11-20: limit policy enforcement event size (OZ#896)
  - `e34f1d8` 2026-11-26: Vesting wallets (OZ#990), alleen een README-regel in accounts
  - `555ecf2` 2026-11-27: social recovery policy (OZ#993)
- Op main staat al een migratiegids "from v0.8.x to 0.9.0" (`@main:packages/accounts/README.md`, sectie "Migration Guide: from v0.8.x to 0.9.0"). Er bestaat nog geen tag v0.9.0.

### Status van de gevraagde PR's

| Nummer | Soort | Status | In v0.8.0? | Op main? |
|---|---|---|---|---|
| OZ#957 | PR, docs (spending_limit telt geautoriseerde bedragen) | **Gesloten zonder merge** (2026-10-29) | Nee | Nee |
| OZ#975 | **Issue**, geen PR (`gh pr view 975` geeft "Could not resolve to a PullRequest") | Open | n.v.t. | n.v.t. |
| OZ#998 | PR, docs + test harness (lost OZ#975 op) | **Open**, review vereist | Nee | Nee |

---

## 2. De Policy-trait (v0.8.0)

Bron: `@v0.8.0:packages/accounts/src/policies/mod.rs`

```rust
pub trait Policy {
    type AccountParams: FromVal<Env, Val>;                         // r.48

    fn enforce(e: &Env, context: Context,                          // r.79-85
               authenticated_signers: Vec<Signer>,
               context_rule: ContextRule, smart_account: Address);

    fn install(e: &Env, install_params: Self::AccountParams,       // r.118-123
               context_rule: ContextRule, smart_account: Address);

    fn uninstall(e: &Env, context_rule: ContextRule,               // r.162
                 smart_account: Address);
}
```

- `enforce` valideert en wijzigt state in één stap. Het moet panicken als de voorwaarden niet kloppen, en de smart account moet het autoriseren (r.44-45, r.50-70).
- Geen van de drie methodes heeft een default-implementatie (r.72-78, r.113-117, r.157-161).
- `uninstall` moet panicken als de policy niet geïnstalleerd is (r.128-130). De account roept `uninstall` aan via `try_uninstall`. Panickt `uninstall`, dan wordt het event van de policy teruggedraaid, maar `PolicyRemoved` van de account gaat wel uit (r.151-155).
- Policies kunnen door meerdere accounts gedeeld worden. Dan hoort de storage multi-tenant te zijn (r.36-40).
- De `#[contractclient]`-macro werkt niet met associated types. Daarom bestaat er een interne kopie `PolicyClientInterface`, waarin `install_params` een `Val` is (r.165-185).
- **`can_enforce` bestaat niet meer.** Het is in 0.7.0 verwijderd: `@v0.8.0:packages/accounts/README.md:579-600` ("The `can_enforce()` method has been removed"). In `src/` komt het nergens meer voor (grep).

### Op main (nog niet gereleased)

- De signaturen van de trait zijn gelijk gebleven. Nieuw zijn `EnforcedContext` en `EnforcedExecutable` (contracttypes), plus een helper `authenticated_signer_ids` (`git diff v0.8.0 origin/main -- packages/accounts/src/policies/mod.rs`, OZ#896).
- Breaking change voor events: de `*_enforced`-events bevatten niet langer de volledige `Context`. Ze bevatten nu `EnforcedContext`, en `context_rule_id` is verhuisd naar de topics (`@main:packages/accounts/README.md`, "Migration Guide: from v0.8.x to 0.9.0").

### Voorbeeld van een policy als contract

`@v0.8.0:examples/multisig-smart-account/spending-limit-policy/src/contract.rs:24-65`: `#[contract]` plus `#[contractimpl] impl Policy for ...`. De drie methodes delegeren naar de functies in `stellar_accounts::policies::spending_limit`. Extra publieke functies (`get_spending_limit_data`, `set_spending_limit`) staan in een tweede `#[contractimpl]`-blok (r.67 e.v.). Het crate-type is `cdylib` (Cargo.toml van het voorbeeld).

---

## 3. spending_limit als voorbeeld van een stateful policy (v0.8.0)

Bron: `@v0.8.0:packages/accounts/src/policies/spending_limit.rs`

**Opslag**
- Key: `SpendingLimitStorageKey::AccountContext(Address, u32)`, dus per (smart_account, context_rule.id) (r.143-148, gebruikt op r.191, 247, 353, 409 en 456).
- Data: `SpendingLimitData { spending_limit, period_ledgers, spending_history: Vec<SpendingEntry>, cached_total_spent }` (r.97-108).
- Persistent storage. TTL wordt verlengd bij lezen: extend 30 dagen, drempel 29 dagen (r.152-154, r.192-201).
- `MAX_HISTORY_ENTRIES = 815`, omdat de data in één ledger-entry van maximaal 65.536 bytes moet passen (r.156-169).

**require_auth**
- `smart_account.require_auth()` staat als eerste regel in `enforce` (r.241), `set_spending_limit` (r.347), `install` (r.400) en `uninstall` (r.454).

**enforce, stap voor stap** (r.233-319)
1. Is `authenticated_signers` leeg, dan `NotAllowed` (r.243-245).
2. Alleen `Context::Contract` met `fn_name == symbol_short!("transfer")` wordt geaccepteerd (r.251-253).
3. Bedrag = `args.get(2)` via `i128::try_from_val` (r.254-255). Dat is het derde argument van `transfer(from, to, amount)`. **Het `to`-argument (`args.get(1)`) wordt niet gelezen.**
4. Bedrag < 0 geeft `LessThanZero` (r.256-258). Bedrag == 0 wordt altijd toegestaan, zonder dat er iets wordt opgeslagen (r.269-271).
5. Oude entries worden opgeruimd en er volgt een limietcheck (r.275-287). Daarna een capaciteitscheck, `push`, `set` en het event (r.289-307).
6. Elke andere context, elke andere functie of een niet-decodeerbaar bedrag valt door naar `NotAllowed` (r.314-318).

**install** (r.393-431)
- Alleen `ContextRuleType::CallContract(_)` is toegestaan, anders `OnlyCallContractAllowed`. Zo zit de policy vast aan één tokencontract (r.367-369, r.402-404).
- Valideert de parameters (r.406-408). Een tweede install op dezelfde key geeft `AlreadyInstalled` (r.411-413).

**Events** (`#[contractevent]`, r.43-83)
- `SpendingLimitEnforced { #[topic] smart_account, context, context_rule_id, amount, total_spent_in_period }`
- `SpendingLimitInstalled`, `SpendingLimitChanged`, `SpendingLimitUninstalled`: elk met `#[topic] smart_account` en `context_rule_id` in de data.
- Op main heeft `SpendingLimitEnforced` ook `context_rule_id` als topic, en `context: EnforcedContext` (OZ#896).

**Foutcodes** `SpendingLimitError` (r.121-141): 3220 SmartAccountNotInstalled, 3221 SpendingLimitExceeded, 3222 InvalidLimitOrPeriod, 3223 NotAllowed, 3224 HistoryCapacityExceeded, 3225 AlreadyInstalled, 3226 LessThanZero, 3227 OnlyCallContractAllowed.

**Foutcode-ranges**
- `@v0.8.0:Architecture.md:261`: "3900–3999 | Third-party smart-account policies".
- `@v0.8.0:Architecture.md:266`: "The library never allocates codes in 3900–3999; that block is reserved for smart-account policies built outside this repository."
- Ingevoerd via OZ#928, op verzoek uit OZ#850.
- Codes die OZ zelf gebruikt: 3200 (simple_threshold), 3210 (weighted), 3220 (spending_limit) en op main 3230 (social_recovery).

---

## 4. Context rules (v0.8.0)

Bron: `@v0.8.0:packages/accounts/src/smart_account/storage.rs` (st) en `.../smart_account/mod.rs` (mod)

**Types**
- `ContextRuleType` (st:180-191): `Default`, `CallContract(Address)`, `CreateContract(BytesN<32>)` en `CreateContractExternalRef(Address, String)`.
- `ContextRule` (st:195-214): `id: u32`, `context_type`, `name: String`, `signers: Vec<Signer>`, `signer_ids: Vec<u32>`, `policies: Vec<Address>`, `policy_ids: Vec<u32>` en `valid_until: Option<u32>`.
- `Signer` (st:96-113): `Delegated(Address)` of `External(Address /*verifier*/, Bytes /*key*/)`.
- `AuthPayload` (st:143-148): `signers: Map<Signer, Bytes>` en `context_rule_ids: Vec<u32>`, één ID per auth-context, uitgelijnd op index.
- `AuthDigestPreimage` (st:157-175): `{ account, signature_payload, context_rule_ids }`. De digest is `sha256(to_xdr)`.

**valid_until**
- Dit is een ledger-sequence, geen timestamp (mod:26, st:213).
- Bij auth: is `valid_until < ledger().sequence()`, dan `UnvalidatedContext` (st:321-325). Op de ledger `valid_until` zelf is de rule dus nog geldig.
- Bij aanmaken of wijzigen: een waarde in het verleden geeft `PastValidUntil` (3005) (st:823-828, st:958-963).

**Limieten** (mod:573-580)
- `MAX_POLICIES = 5` en `MAX_SIGNERS = 15` per rule. `MAX_NAME_SIZE = 20` bytes. `MAX_EXTERNAL_KEY_SIZE = 256` bytes.
- Een rule zonder signers én zonder policies geeft `NoSignersAndPolicies` (st:491-505).
- Er is geen maximum meer op het aantal rules. `TooManyContextRules` is vervangen door `MathOverflow` (`@v0.8.0:packages/accounts/README.md:610`).

**Hoe signers bij `enforce` komen** (`do_check_auth`, st:629-689)
1. Het aantal `context_rule_ids` moet gelijk zijn aan het aantal `auth_contexts`, anders `ContextRuleIdsLengthMismatch` (st:635-637).
2. Elke context wordt gevalideerd tegen de rule die de caller heeft gekozen, via `get_validated_context_by_id` (st:312-367):
   - is de rule verlopen, dan reject
   - het type moet matchen; `Default` matcht alles (st:327-352)
   - `matched_signers` = de signers van de rule die ook in `AuthPayload.signers` zitten (st:353-356)
   - **heeft de rule geen policies, dan moeten álle rule-signers gematcht zijn; heeft hij wel policies, dan "defer full validation to enforce()"** (st:358-364)
3. Elke signer in `AuthPayload` moet bij minstens één gekozen rule horen, anders `UnauthorizedSigner` (3016). Daarna volgt authenticatie (st:665-674).
4. Per (rule, context) roept de account `PolicyClient::new(e, &policy).enforce(&context, &matched_signers, &rule, &e.current_contract_address())` aan voor elke policy (st:676-686).
- `enforce` krijgt dus alleen de **geauthenticeerde signers die bij die rule horen**, niet alle signers van de rule.
- Er wordt niet over rules geïtereerd: "The caller explicitly selects which rule to validate against" (mod:27-28, mod:54-57). Alle policies van een rule moeten slagen (mod:62).

**Installatie van een policy**
- `add_policy(e, context_rule_id, policy: &Address, install_param: Val)` (st:1291). Ook bij `add_context_rule` worden policies meegegeven (mod:277-282).
- Lifecycle-beschrijving: `@v0.8.0:packages/accounts/README.md:152-160`.

**Relevante caveats uit de README** (`@v0.8.0:packages/accounts/README.md`)
- r.170-190: policies krijgen geen melding als signers van hun rule veranderen.
- r.170-190: wie de laatste admin-rule verliest, zit permanent op slot.
- r.464-471: meerdere rules voor dezelfde context kunnen naast elkaar bestaan. "Remove outdated permissive rules".
- r.309-322: het voorbeeld voor AI-agents noemt een `whitelist_policy` en een `balance_policy`. **Die bestaan niet als code in de repo.** Het is alleen een illustratie (zie §8).

---

## 5. OZ#957: spending_limit telt geautoriseerde bedragen

- PR #957 (auteur ninglinLiu) lost issue OZ#908 op (auteur brozorec, 2026-09-28, nog open). De PR is op 2026-10-29 **gesloten zonder merge**. In de PR-thread staat geen reden; de enige comment is een CodeRabbit-melding over de rate limit.
- De inhoud van OZ#908, door een maintainer zelf gemeld:
  - `enforce` boekt het opgegeven `transfer`-bedrag tijdens `__check_auth`, dus vóórdat de root-invocation draait.
  - Als de root slaagt zonder de opgegeven `transfer` aan te roepen, blijft het bedrag toch geboekt.
  - Citaat: "This is inherent to Soroban custom accounts: `__check_auth` sees the full declared tree once, and nothing at the end of the transaction requires every declared sub-invocation to have run." Het model is "correct as designed". Alleen de docs moeten worden aangepast.
  - Integratie-advies: roots die een transfer laten afhangen van mutable state moeten falen in plaats van een no-op te doen. Relayed entries horen een korte `signature_expiration_ledger` te krijgen.
  - Herstel: `set_spending_limit` verhoogt de limiet maar laat de history staan. Uninstall en daarna opnieuw installeren reset de history.
- Op main is de docstring van spending_limit nog de oude ("intersects transfer operations", `@main:packages/accounts/src/policies/spending_limit.rs:3-5`).
- Gerelateerd, open: OZ#974 ("keep the window in a fixed-size entry instead of a per-payment history").

## 6. OZ#975 en OZ#998: policies die zonder signers autoriseren

- **OZ#975** (issue van brozorec, 2026-11-13, open). De kern:
  - Heeft een rule minstens één policy, dan slaat de account de controle "alle signers getekend" over (st:358-364). Elke policy krijgt alleen de signers die echt getekend hebben.
  - Citaat: "A policy that never looks at `authenticated_signers` therefore authorizes the context with an empty signer set, and attaching such a policy to an N-of-N rule removes the signature requirement entirely."
  - Ook: `spending_limit` eist maar ≥1 signer. Op een rule met 3 signers accepteert het dus elk van die drie.
  - De docs-site claimt dat een rule met alleen een policy "a spending limit without signature checks" mogelijk maakt. Dat klopt niet: spending_limit weigert een lege set met 3223.
  - Voorstellen: een Security Warning bij `Policy::enforce`, documentatie, een docs-pagina voor custom policies (keying op `(smart_account, context_rule_id)`, event-grootte OZ#852, foutcodes OZ#850), en een `testutils`-feature in `stellar-accounts`.
  - v0.8.0 heeft **geen** `testutils`-feature (`@v0.8.0:packages/accounts/Cargo.toml`).
- **OZ#998** (PR van dubzn, 2026-11-27, open, `REVIEW_REQUIRED`, branch `fix/policy-signer-docs-#975`):
  - Voegt een `# Security Warning` toe aan `Policy::enforce`. Daarin staat: "Once a rule has policies, those policies alone determine which signers are required ... If every policy accepts an empty signer set and its other conditions are met, the rule authorizes the call without signatures." (`gh pr diff 998`)
  - Documenteert dat `spending_limit` met `simple_threshold` gecombineerd moet worden als een rule meer dan één signer heeft.
  - Voegt `packages/accounts/src/testutils/` toe: smart account plus policy registreren en de echte `__check_auth` draaien met gekozen Ed25519-signers.
- **Bewust gebruik zonder signers, alleen op main**: de `social_recovery`-policy (OZ#993) draait op een rule **zonder signers**. `enforce` negeert `_authenticated_signers` en laat maar één exacte call toe (`add_context_rule(Default, "recovered", None, signers, {})`). Dat mag pas na een guardian-quorum plus `delay_ledgers` (`@main:packages/accounts/src/policies/social_recovery.rs:9-44`, `enforce` r.708-746).

---

## 7. Versies

| Component | Versie | Bron |
|---|---|---|
| Onze workspace | `soroban-sdk = "29"`, lock: **29.0.1** | `Cargo.toml:8`, `Cargo.lock:1670-1671` |
| stellar-accounts v0.8.0 | `soroban-sdk = "28.0.0"` (= `^28.0.0`) | `@v0.8.0:Cargo.toml:60`; crates.io deps van 0.8.0: `soroban-sdk ^28.0.0` |
| stellar-accounts main | nog steeds `soroban-sdk = "28.0.0"` | `git show origin/main:Cargo.toml` r.60 |
| stellar-accounts v0.7.3 | `soroban-sdk 26.1.0` | `git show v0.7.3:Cargo.toml` r.55 |
| Nieuwste soroban-sdk | 30.0.0 (2026-11-24) | crates.io API |
| Testnet | protocol **30** (RPC 30.0.1, core 30.0.0) | `getNetwork` / `getVersionInfo` op soroban-testnet.stellar.org, 2026-11-29 |

- **Past 0.8.0 bij onze 29.0.1? Nee, niet zonder iets aan te passen.**
  - `^28.0.0` sluit 29.x uit (semver).
  - OZ#972 (gesloten 2026-11-26) zegt: "SDK 29's env pins `soroban-wasmi =0.31.1-soroban.29.0.0`, so one lockfile cannot hold SDK 28 and 29, and resolution fails". Dat ging over hun eigen workspace. Dezelfde pin geldt als wij 29 en 28 combineren. Zelf niet getest.
- Upgradeplannen bij OZ:
  - OZ#972 (bump naar 29.0.1) is gesloten en vervangen door **OZ#995** "Update soroban-sdk to 30.0.0" (open, 2026-11-26).
  - Blokkades volgens #995: `soroban-poseidon` en `ultrahonk_soroban_verifier` eisen nog `^28`. Beide zijn alleen nodig voor `stellar-confidential`.
  - #995 noemt protocol 30 "now live on mainnet and testnet".
  - In #972 staat: "With both crates patched locally to SDK 29, no source changes are needed".
- Een SDK-29-versie van stellar-accounts is **niet gevonden**, als release noch als branch.

### smart-account-kit (`stellar/smart-account-kit`)

- Laatste release: **v0.11.0** (2026-11-27). npm-pakket `smart-account-kit` 0.11.0. Main: `d4bb7c6` (2026-11-27).
- **Ondersteunt de v0.8-digest: ja.**
  - CHANGELOG 0.9.0: "Support the stellar-accounts v0.8.0 `AuthDigestPreimage` digest (`preimage-v1`) next to the deployed `legacy-concat` digest. The SDK picks the scheme from the wallet's current WASM hash before every signature."
  - `src/kit/auth-digest-scheme.ts:42-52`: `KNOWN_AUTH_DIGEST_SCHEMES` kent `1b5f4534…` (stellar-contracts@1e513890, legacy-concat), `203e2970…` (v0.7.3, legacy-concat) en `c514d35e…` (**v0.8.0, preimage-v1**).
  - Een onbekende WASM-hash faalt gesloten met `AuthDigestSchemeError`, tenzij de hash via `authDigestSchemes` wordt toegevoegd (CHANGELOG 0.9.0).
- **Het verwacht niet alleen v0.7.x.** Het ondersteunt zowel v0.7.x als v0.8.0, en de README raadt `c514d35e…` (v0.8.0) aan voor nieuwe wallets (CHANGELOG 0.9.0, "Maintenance").
  - Bindings `smart-account-kit-bindings@0.5.0` en `0.6.0` zijn gegenereerd uit de v0.8.0-build (CHANGELOG 0.9.0 en 0.11.0).
- Volgens CHANGELOG 0.9.0 zijn de v0.8.0-policies voor threshold, weighted-threshold en spending-limit gedeployed op testnet en mainnet. Lijst: `docs/deployments-stellar-accounts-0.8-2026-10-25.md` in die repo (niet gelezen).
- Ondersteuning voor main/0.9-wijzigingen (`EnforcedContext`, `social_recovery`): **niet gevonden** (`gh search code` leverde niets op).
- 0.11.0 voegt toe: "CAP-84 muxed contract address (`W…`) support for transfer recipients in `kit.transfer()`".

---

## 8. Audits

Bron: map `@v0.8.0:audits/`
- 0.1.0-RC
- v0.2.0
- v0.3.0-rc.2
- v0.5.0 plus Re-Audit
- v0.6.0
- v0.7.0
- **v0.8.0**

Link: https://github.com/OpenZeppelin/stellar-contracts/tree/v0.8.0/audits

**v0.8.0-rapport** ("Stellar Contracts RC v0.8.0 Audit", gedateerd 2026-10-20, Zeppelin Group Ltd; tekst via `pdftotext`):
- Het is een **diff-audit** van `fbfde38` (2026-08-14) naar `a5bd8cb` (2026-09-18). Uitgevoerd van 2026-09-14 tot 2026-09-29.
- Accounts-bestanden in scope: `policies/spending_limit.rs`, `smart_account/mod.rs`, `smart_account/storage.rs` en `verifiers/webauthn.rs`. **`policies/mod.rs` (de trait) stond niet in de v0.8.0-scope.** De trait was in 0.7.0 al gewijzigd.
- Resultaat: 0 critical, 0 high, 2 medium (geen van beide in accounts), 6 low, 1 note en 3 client-reported. Een van die laatste is CR-01 "Delegated Signers Pass Without Keys When the Delegate Is the Direct Caller".
- Het rapport beschrijft de digest-wijziging: "Signers now commit to a digest binding the signature payload, the account address, and the rule selection".
  - Kanttekening: commit `4529d70` (OZ#868, de digest) is in git **geen voorouder** van `a5bd8cb`. Hij kwam via de release-branch binnen. Volgens de tekst van het rapport viel hij wel onder de review. Dit niet verder uitgezocht.
- Na `a5bd8cb` en vóór de tag kwamen in accounts nog binnen: OZ#868, de SDK-28-bump (OZ#866), [L-02]-docs (OZ#932) en een security-fix uit een fork (`8e25220`, delegated signer bypass).
- **Is de laatste release geaudit?** Er is een v0.8.0-auditrapport en de release kwam dezelfde dag uit. Dus ja, met de kanttekeningen hierboven.
- **Niet geaudit:** alles wat alleen op main staat, waaronder OZ#896 (EnforcedContext) en OZ#993 (social_recovery). Daar is geen rapport voor.

---

## 9. Het `to`-argument als MuxedAddress

- In SDK 29.0.1 is de signatuur `TokenInterface::transfer(env, from: Address, to: MuxedAddress, amount: i128)` (`sdk29:token.rs:154`), en `StellarAssetInterface` heeft dezelfde (`sdk29:token.rs:320`).
- In `__check_auth` komt `Context::Contract(ContractContext { contract, fn_name, args: Vec<Val> })` binnen (`sdk29:auth.rs:167-171`). `to` is dan `args.get(1)`, als ruwe `Val`.
- Zo kom je bij het onderliggende Address:
  - `MuxedAddress::try_from_val(e, &val)` accepteert **beide** tags. Bij een `AddressObject` wordt het een gewone MuxedAddress, anders wordt het via `MuxedAddressObject` geconverteerd (`sdk29:muxed_address.rs:138-152`).
  - Daarna geeft `.address()` het `Address`-deel terug (`sdk29:muxed_address.rs:246-266`). Doc: "The address part is necessary to perform most of the operations, such as authorization or storage."
  - `.id()` geeft `Option<u64>` (r.271) en is alleen bedoeld voor events.
- OZ gebruikt hetzelfde patroon in de token-allowlist: `AllowList::allowed(e, &to.address())` (`@v0.8.0:packages/tokens/src/fungible/extensions/allowlist/storage.rs:165-170`).
- Een MuxedAddress kan geen storage-key zijn ("multiplexed addresses can not be used directly as a storage key", `sdk29:muxed_address.rs:42-45`).
- **Bronnen spreken elkaar tegen over muxed contract-adressen:**
  - De SDK-29.0.1-doc zegt: "Currently only the regular Stellar accounts can be multiplexed, i.e. multiplexed contract addresses don't exist." (`sdk29:muxed_address.rs:39-40`).
  - De SDK-30.0.0-doc zegt: "Both Stellar accounts and contracts can be multiplexed." (`stellar/rs-soroban-sdk@v30.0.0:soroban-sdk/src/muxed_address.rs:39`).
  - CAP-84 "Muxed Contract Addresses" heeft status Implemented en hoort bij protocol 30 (`stellar/stellar-protocol:core/cap-0084.md`).
  - Testnet draait protocol 30, en smart-account-kit 0.11.0 stuurt al `W…`-ontvangers.
- Of `.address()` in SDK 29 werkt op een muxed **contract**-adres dat onder protocol 30 binnenkomt: **niet getest, niet gevonden**.
- spending_limit leest `to` niet, dus OZ heeft hier geen voorbeeld van in accounts (grep `MuxedAddress` in `packages/accounts`: geen treffers, ook niet op main).

---

## 10. Allowlist-, recipient- of delay-policy bij OZ?

Gezocht met `gh search issues` en `gh search prs` op allowlist, whitelist, recipient, destination, delay, timelock, "session policy" en "function whitelist", en met `git branch -r`. Resultaat:

- **Een allowlist- of recipient-policy voor smart accounts: niet gevonden.** Geen code, geen issue, geen PR en geen branch.
- Wat wel bestaat, maar iets anders is:
  - `packages/tokens/.../allowlist` is een allowlist **aan de tokenkant**. De token controleert dan zelf `from` en `to`.
  - OZ#929 / OZ#941 bevatten een "allowlist policy" voor de **confidential token** (compliance). Ook geen account-policy.
- `whitelist_policy` staat alleen in een README-voorbeeld (`@v0.8.0:packages/accounts/README.md:309-322`), zonder implementatie.
- **Delay**:
  - Geen losse delay-policy gevonden.
  - Wel `social_recovery` met `delay_ledgers` (op main, OZ#993, niet gereleased, niet geaudit). Die delay geldt alleen voor recovery.
  - `timelock-controller` in governance is geen account-policy.
- Wel gerelateerd en open:
  - **OZ#858**: voorstel voor een `frequency_limit`-policy, methode-agnostisch.
  - **OZ#850**: een externe policy-generator (gateway-fm/oz-policy-builder) "for the function and argument scoping your primitives don't cover".
  - **OZ#514**: verzamelissue "Smart Accounts enhancements". Daarin: "Policies are the most opinionated piece of the framework so some guidelines ... might be useful", plus de wens om policy-parameters te kunnen updaten.
- Branches op origin: geen enkele naam met policy, allow, recip, delay, white of session. `rwa-muxed-address-event` gaat over RWA-tokens.

---

## 11. Vergelijking Crossmint

Extra controle van 2026-11-29: SPEC.md naast de Token Transfer Policy van Crossmint gelegd, om randgevallen te vinden die wij gemist hebben. We kopiëren geen code (Apache 2.0); we leren alleen van de aanpak. De voorstellen S1-S4 en E1-E5 zijn op 2026-11-29 doorgevoerd in SPEC.md (zie "Status van de voorstellen").

### Bron en notatie

- Referentie-clone: `C:\Users\beldi\Desktop\Belvi\APPS\_referentie\stellar-smart-account` (buiten deze repo), gecloned op 2026-11-29.
- Commit `de19a4543b3fe58952f634217a226ffd590709dd` (2026-11-17, "ci(release): limit GITHUB_TOKEN to contents: write (#140)"), branch `main`.
- **`cm:pad:regel`** = `contracts/smart-account/src/pad` in die clone. **`cmi:pad:regel`** = `contracts/smart-account-interfaces/src/pad`.
- **`cmt:regel`** = `cm:tests/token_transfer_policy_test.rs:regel`.
- **Halborn §x** = het auditrapport `security/reviews/Stellar_Smart_Account_Nov_2026.pdf`. Ondanks de bestandsnaam is het een Halborn-audit van 2026-03-25 tot 2026-04-01, laatst bijgewerkt 2026-04-24. Uitkomst: 0 critical, 0 high, 1 medium, 2 low, 6 informational. Alles is opgelost.
- Crossmint gebruikt `soroban-sdk = "27.0.0"` (workspace-`Cargo.toml`). Wij gebruiken 28.0.0.
- **`sdk28:pad:regel`** = `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/soroban-sdk-28.0.0/src/pad`.

### Hoe hun policy aan het account hangt

Het model verschilt fundamenteel van OZ. Dat bepaalt welke vergelijkingen zinvol zijn.

- De policy is **geen apart contract**. Het is een struct die in de account-code zelf zit: `SignerPolicy::TokenTransferPolicy(TokenTransferPolicy)` (`cmi:auth/types.rs:60-63`).
- De policy hangt aan een **signer**, niet aan een rule: `SignerRole::Standard(Option<Vec<SignerPolicy>>, u64 /*expiry*/)` (`cmi:auth/types.rs:49-54`).
- Velden (`cmi:auth/types.rs:11-27`): `policy_id`, `token`, `limit: Option<i128>`, `reset_window_secs: u64`, `allowed_recipients: Option<Vec<Address>>`, `expiration: u64` (Unix-tijd, 0 = nooit).
- `Authorizer::check` verifieert eerst alle handtekeningen. Daarna is het genoeg dat **één** signer alle contexts autoriseert (`cm:auth/core/authorizer.rs:17-80`).
- Een Standard-signer mag nooit een context op het account zelf autoriseren (`needs_admin_approval`, `cm:auth/permissions.rs:76-93`). Dat is hun tegenhanger van onze §2 ("Waarom de agent de beheerfuncties niet kan aanroepen").
- Heeft een signer meerdere policies, dan is het **OF**: de eerste policy die ja zegt, beslist (`cm:auth/permissions.rs:99-106`). Bij OZ is het **EN**: alle policies van de rule moeten slagen (NOTES §4, mod:62).
- De policy krijgt **alle** contexts van de auth-entry tegelijk, en moet ze allemaal goedkeuren (`cm:auth/policy/token_transfer.rs:28-82`). Bij OZ krijgt `enforce` één context per keer.
- De allowlist wordt gewijzigd via `update_signer` door een admin. Dat gaat **meteen** in (`cm:account.rs:182-212`).

### Wat hun `TokenTransferPolicy` controleert

Bron: `cm:auth/policy/token_transfer.rs`.

| Controle | Crossmint | recipient-guard (SPEC §3.4) |
|---|---|---|
| Contexttype | Alleen `Context::Contract`, anders weigeren (r.75-77) | Zelfde (controle 5) |
| Contract | `contract == policy.token` (r.44-46) | Zelfde (controle 5) |
| Functie | `fn_name == "transfer"` (r.47-49) | Zelfde (controle 6) |
| Aantal args | `args.len() == 3` (r.50-52) | Zelfde (controle 7) |
| `from` (`args[0]`) | **Niet gelezen** | Moet `smart_account` zijn (controle 8) |
| Ontvanger (`args[1]`) | `Address::try_from_val`, daarna lineair zoeken in `Vec<Address>` (r.55-63) | `MuxedAddress::try_from_val`, exacte match op `(address, id)` (§3.3) |
| Geen allowlist | `None` = **elke ontvanger toegestaan** (`cmi:auth/types.rs:23`) | Er is altijd een lijst; leeg = alles geweigerd |
| Bedrag | `< 0` geweigerd, `0` toegestaan (r.66-69) | `<= 0` geweigerd (controle 10) |
| Plafond | `limit` per venster, `reset_window_secs` op timestamp (r.86-127) | Geen; combineren met OZ `spending_limit` |
| Vervaldatum | `expiration` op timestamp, `>` dus op de grens nog geldig (r.149) | Geen eigen vervaldatum |
| Wachttijd nieuwe ontvanger | Geen | `delay_ledgers` |
| Lengte allowlist | Geen maximum, geen controle op dubbele adressen | Max 20, `Map` (geen dubbelen) |

### Bevindingen

Per bevinding: bron, en wat het voor ons betekent. **S** = voorstel voor SPEC.md, **T** = voorstel voor extra of aangepaste test, **P** = punt voor de pitch, **–** = geen actie.

#### B1. Muxed ontvanger: zij weigeren elke muxed betaling [P]

- Crossmint leest `to` met `Address::try_from_val` (`cm:auth/policy/token_transfer.rs:56`).
- Die conversie accepteert alleen een `AddressObject` (`sdk28:address.rs:110-118`). Een muxed adres komt binnen als `MuxedAddressObject` en faalt dus. De policy weigert dan (r.60-62).
- `MuxedAddress::try_from_val` accepteert beide tags (`sdk28:muxed_address.rs:138-152`). Dat gebruiken wij (SPEC §3.3).
- Gevolg bij Crossmint: veilig (fail-closed), maar een agent kan nooit naar een beursadres met een sub-nummer betalen. Ze maken ook geen onderscheid per sub-nummer.
- Hun tests gebruiken nooit een muxed adres (grep `muxed` in de clone: alleen een script dat een classic transactie bouwt, `scripts/upgrade-wallet/src/main.rs:43`).
- Voor ons: bevestigt §3.3. Geen SPEC-wijziging.
- **Kanttekening voor de pitch:** of een muxed `to` echt als `MuxedAddressObject` in `__check_auth` aankomt, is nog niet geverifieerd (NOTES open vraag 4). Pas claimen na de testnet-test uit SPEC §7.1.

#### B2. `from` wordt bij hen niet gecontroleerd [P, klein]

- `args[0]` wordt nergens gelezen (`cm:auth/policy/token_transfer.rs:35-79`). Hun testhelper zet `from` op een willekeurig adres en de tests slagen (`cmt:30-36`).
- Het praktische risico is klein. Een SAC vraagt alleen `from.require_auth()`. Een transfer met een andere `from` komt dus normaal niet in de auth-boom van het account. De policy hangt ook vast aan één token.
- Wij hebben controle 8 als extra laag (SPEC §3.4). In de pitch hooguit als "defense in depth" noemen, niet als lek bij Crossmint.

#### B3. Geen allowlist betekent bij hen "alles mag" [P]

- `allowed_recipients: None` = elke ontvanger (`cmi:auth/types.rs:23`, `cmt:390`). `Some([])` = niemand (`cmt:405`).
- Een vergeten veld geeft dus een open signer. Bij recipient-guard bestaat die toestand niet: zonder installatie `NotInstalled`, met een lege lijst altijd 3906.
- Voor ons: een expliciete test dat een lege lijst alles weigert ontbreekt nog. Zie T-voorstel E1.

#### B4. Nieuwe ontvanger is bij hen meteen actief [P]

- `update_signer` schrijft de nieuwe policy direct weg (`cm:account.rs:182-212`). Er is geen wachttijd en geen annuleervenster.
- Een admin die via phishing een toevoeging tekent, geeft de aanvaller dus meteen een actieve ontvanger. Dat is precies het geval dat onze `delay_ledgers` afdekt (SPEC §2, "Waar de wachttijd tegen beschermt").
- Eerlijk blijven: onze wachttijd beschermt ook alleen het `add_recipient`-pad, niet uninstall plus install (SPEC §2).

#### B5. Allowlist en plafond zitten bij hen in één struct [P]

- Halborn §7.2 (Low): een wijziging van `allowed_recipients` zette de uitgaventeller terug op 0, omdat de hele policy werd vervangen.
- Opgelost door policies te vergelijken op `policy_id` in plaats van op de volledige struct (`cm:account.rs:451-519`). Getest in `cmt:871`.
- Bij ons zijn allowlist en plafond **aparte policies** op dezelfde rule (recipient-guard + OZ `spending_limit`). `add_recipient` raakt de opslag van `spending_limit` niet. Die koppeling kan dus niet ontstaan.
- Om dat in de pitch te mogen zeggen, hoort er een integratietest bij. Zie E4.

#### B6. OF- tegenover EN-semantiek bij meerdere policies [P]

- Bij Crossmint autoriseert de eerste policy die ja zegt (`cm:auth/permissions.rs:99-106`). Een extra externe allowlist naast de ingebouwde `TokenTransferPolicy` zou het dus **ruimer** maken, niet strenger.
- Bij OZ moeten alle policies van een rule slagen (NOTES §4). recipient-guard + `spending_limit` + `simple_threshold` stapelen dus als EN.
- Voor ons: geen wijziging. E4 bewijst de EN-combinatie.

#### B7. Vervaldatum [S]

- Crossmint heeft `expiration` op de policy (`cm:auth/policy/token_transfer.rs:149`) en een vervaldatum op de signer (`cm:auth/permissions.rs:88-90`). Getest in `cmt:260` en `cmt:283`.
- Wij hebben geen eigen vervaldatum. OZ heeft `valid_until` op de context rule, in ledgers (NOTES §4, st:321-325). Dat dekt hetzelfde af voor de hele agent-rule.
- Voorstel S3: in SPEC §1 expliciet maken dat een vervaldatum via `valid_until` van de rule loopt. Optioneel een integratietest (E3).

#### B8. Meerdere contexts in één auth-entry [T]

- Crossmint telt alle transfers in één entry op (`cmt:179`) en weigert een entry waarin één context niet past (`cmt:335`).
- Bij OZ wordt elke context apart gevalideerd, met een eigen gekozen rule (NOTES §4, st:629-689). Toch is het een randgeval dat wij nergens testen: een agent stopt een goede en een foute transfer in één transactie.
- Voorstel E2 (laag I).

#### B9. Bedrag 0 [–]

- Crossmint staat 0 toe (`cm:auth/policy/token_transfer.rs:67`, `cmt:119`). OZ `spending_limit` ook (NOTES §3).
- Wij weigeren 0 met 3905 (T06). Strenger en goedkoop. Geen wijziging.

#### B10. TTL bij een geweigerde controle [T, verduidelijking]

- `cmt:937` test dat een **geweigerde** controle toch de TTL van de teller verlengt. Die test roept `is_authorized` direct aan. Op het netwerk wordt een mislukte `__check_auth` volledig teruggedraaid, inclusief `extend_ttl`. De test zegt dus alleen iets als een andere policy de auth daarna toch goedkeurt (OF-semantiek, B6).
- Bij ons panickt `enforce` bij weigering. Alles wordt dan teruggedraaid.
- Voorstel E5: in T37 vastleggen dat we de TTL alleen op het succespad controleren.

#### B11. Gearchiveerde entry leest nooit als "leeg" [S + T]

- `cmt:1055` laat de TTL van de teller verlopen en eist dat de volgende uitgave faalt. Het commentaar zegt: op het netwerk herstelt protocol 23 de entry automatisch met de oude waarde; de SDK-testhost breekt de toegang af.
- Hun doc-comment zegt hetzelfde (`cmi:auth/types.rs:20-21`). Halborn §7.5 ook ("do not constitute a security vulnerability on networks running Protocol 23 (CAP-0066)").
- **Correctie (2026-11-29): de testhost breekt de toegang níet af, in elk geval niet in SDK 28.**
  - Eigen probe (tijdelijke test, daarna verwijderd): een contract schrijft een persistent entry met TTL 100. Daarna gaat de ledger 10.000 verder en leest een nieuwe aanroep de entry. Resultaat: `Ok(Ok(Some(7)))`, de oude waarde, zonder panic.
  - Dat klopt met de TODO in onze eerste versie van T37 (stap 4a).
  - Hun test slaagt om een andere reden: de teller staat al op de limiet. De oude waarde (1000) plus 1000 is meer dan 1000, dus ook een gelezen entry geeft een weigering. De test bewijst dus niet dat de host afbreekt. Crossmint draait op SDK 27; dat hebben we niet nagekeken.
- Voor ons: de SDK-28-testhost gedraagt zich als het netwerk na automatisch herstel. T37 test daarom dat de lijst met de oude inhoud terugkomt, niet dat `enforce` faalt. Zie de volgende sectie en S1/S2.

#### B12. Plugins bij een technische fout overgeslagen [–]

- Panickt een plugin in `on_auth` door een technische fout, dan logt Crossmint dat en gaat door (`cm:auth/core/authorizer.rs:112-120`). Dat was hun oplossing voor Halborn §7.1 (Medium, een kapotte plugin blokkeerde het hele account).
- Hun `ExternalPolicy` faalt wel dicht (`cm:auth/policy/external.rs:22-38`).
- Niet relevant voor recipient-guard: OZ roept `enforce` aan zonder `try_` (NOTES §4, st:676-686), dus een panic weigert altijd. Geen actie.

### T37: gearchiveerde persistent entries sinds protocol 23

Bronnen:
- Stellar-docs, "State Archival": https://developers.stellar.org/docs/learn/fundamentals/contract-development/storage/state-archival
- CAP-0066 (status Final, protocol 23): https://github.com/stellar/stellar-protocol/blob/master/core/cap-0066.md

Wat er gebeurt:
1. Archived persistent en instance entries "can be automatically restored before a host function runs". Voorwaarde: ze staan in de restore-lijst van de transactie. Die lijst wordt "usually populated during transaction simulation" (docs).
2. In CAP-0066: "any archived state is automatically restored prior to host function invocation". De keys staan in `archivedSorobanEntries` (indexen in de readWrite-footprint). Een archived key mag niet in de readOnly-footprint staan.
3. Zonder die vermelding faalt de transactie met `INVOKE_HOST_FUNCTION_ENTRY_ARCHIVED` (CAP-0066). De docs: zonder simulatie "automatic restoration will not occur and the transaction will fail".
4. Een archived entry "can never be re-created. They must instead be restored" (docs). Hij komt dus terug met de oude inhoud. CAP-0066 noemt in de restore-meta "the complete LedgerEntry of the restored entry". Geen van beide zegt letterlijk "prior value", maar het volgt hieruit. Na herstel krijgt de entry een minimale TTL ("minimum required ttl following restore", CAP-0066).
5. Fees: "normal rent and fees still apply" (docs). Rent wordt berekend op de eindtoestand na de aanroep (CAP-0066). De docs noemen geen betaler. Wel: met `RestoreFootprintOp` kan een ontwikkelaar zelf betalen "as opposed to their users". Standaard betaalt dus de indiener van de transactie: bij ons de agent of de relayer.
6. Temporary entries worden bij TTL 0 wel definitief verwijderd (docs). Wij gebruiken persistent, dus dat geldt niet.

Gevolg voor recipient-guard:
- SPEC §4 zegt nu: "`enforce` faalt dan dicht tot de entry hersteld is." Op testnet (protocol 30) klopt dat alleen voor een transactie zonder restore-lijst. Een gesimuleerde transactie herstelt de entry automatisch in dezelfde transactie. Daarna draait `enforce` op de **oude, complete lijst** en gaat de betaling gewoon door.
- Dat is veilig. De lijst komt nooit leeg of "niet geïnstalleerd" terug. Een tweede `install` op dezelfde key kan niet, want de entry kan niet opnieuw worden aangemaakt.
- Een wachtende ontvanger blijft goed werken. `active_from` is een ledger-nummer en loopt door tijdens archivering.
- Kosten: de eerste betaling na archivering betaalt extra restore-rent.
- De SDK-28-testhost archiveert niet. Na de TTL leest een contract gewoon de oude waarde (B11). "Faalt dicht" is dus alleen op het netwerk te zien, bij een transactie zonder restore-lijst. Dat hoort bij een testnet-test, niet bij een unittest.

### Pitch-punten

Drie verschillen met Crossmint die we hard kunnen maken:

1. **Wachttijd voor nieuwe ontvangers.** Bij Crossmint is een toegevoegde ontvanger meteen actief (`cm:account.rs:182-212`). Bij recipient-guard pas na `delay_ledgers`, met een `RecipientAdded`-event en een annuleervenster (SPEC §2, T02, T14). Eerlijk erbij zeggen: de wachttijd geldt alleen voor `add_recipient`, niet voor uninstall plus install (SPEC §2).
2. **Geen "alles mag"-toestand.** Bij Crossmint betekent `allowed_recipients: None` dat elke ontvanger mag (`cmi:auth/types.rs:23`). Bij recipient-guard is er altijd een lijst; een lege lijst weigert alles (SPEC §3.4 `install` stap 7, T25).
3. **Allowlist en plafond zijn aparte policies.** Bij Crossmint zitten ze in één struct; een lijstwijziging zette de uitgaventeller terug op 0 (Halborn §7.2, opgelost). Bij ons staan recipient-guard en `spending_limit` als aparte policies op één rule, en OZ eist dat ze allebei slagen. Hard te maken zodra T41 groen is.

**Muxed adressen:** niet claimen tot de testnet-test uit SPEC §7.1 groen is. Op papier weigert Crossmint elke muxed ontvanger (B1), maar we hebben nog niet geverifieerd hoe een muxed `to` in `__check_auth` aankomt.

### Status van de voorstellen

Doorgevoerd op 2026-11-29: S1 (§4), S2 (T37), S3 (§1), S4 (§3.4). E1 in T01 en T25, E2-E4 als T39-T41 (nieuwe §6.6, laag I), E5 in T37. S2 wijkt af van het oorspronkelijke voorstel hieronder, door de correctie in B11.

### Voorstellen voor SPEC.md (oorspronkelijk)

| # | Plek | Voorstel | Bron |
|---|---|---|---|
| S1 | §4, "Gearchiveerde entry" | Herschrijven: op protocol ≥ 23 herstelt een gesimuleerde transactie de entry automatisch met de oude inhoud, waarna `enforce` normaal draait. Zonder restore-lijst faalt de transactie met `INVOKE_HOST_FUNCTION_ENTRY_ARCHIVED`. De indiener betaalt de restore-rent. De lijst kan nooit als leeg of niet-geïnstalleerd terugkomen. | B11, sectie T37 |
| S2 | §6.5, T37 | Falende kant herformuleren: "In de testhost breekt toegang tot een verlopen entry af; `enforce` geeft nooit `NotInstalled` en nooit een lege lijst." Plus een regel dat het netwerkgedrag (automatisch herstel) niet in een unit-test te dekken is. **Doorgevoerd in aangepaste vorm:** de testhost breekt niet af (B11). T37 test nu dat de lijst met de oude inhoud terugkomt. Alleen het geval zonder restore-lijst is niet als unittest te dekken. | B11 |
| S3 | §1 "Buiten scope" of §2 | Vermelden: geen eigen vervaldatum; gebruik `valid_until` van de context rule (ledger-sequence) om de agent-rule te laten verlopen. | B7 |
| S4 | §3.4, `install` stap 7 | Toevoegen: "Met een lege startlijst wordt elke transfer geweigerd (3906)." Zo is expliciet dat er geen "geen lijst = alles mag" bestaat, anders dan bij Crossmint. | B3 |

### Voorstellen voor tests (oorspronkelijk)

| # | Test | Moet slagen | Moet falen | Laag | Bron |
|---|---|---|---|---|---|
| E1 | T25 en T01 uitbreiden | Lijst `[X, Y]`: transfer naar `X` én naar `Y` slaagt | Lege startlijst: transfer naar willekeurig adres → 3906 | U | B3, `cmt:405`, `cmt:422` |
| E2 | Nieuw: meerdere contexts in één auth-entry | Twee transfers naar actieve `X` in één entry | `[transfer X, transfer Y]` met `Y` niet op de lijst → hele auth geweigerd; `[transfer X, call op ander contract]` → geweigerd | I | B8, `cmt:179`, `cmt:335` |
| E3 | Nieuw (optioneel): rule verlopen | Transfer op ledger `valid_until` | Transfer op `valid_until + 1` → `UnvalidatedContext` van de account | I | B7, `cmt:260` |
| E4 | Nieuw: samen met `spending_limit` | `add_recipient` en `remove_recipient` laten de history van `spending_limit` ongemoeid; transfer onder de limiet naar actieve ontvanger slaagt | Transfer boven de limiet naar actieve ontvanger → fout van `spending_limit` (3221) | I | B5, B6, Halborn §7.2 |
| E5 | T37 verduidelijken | TTL-controle alleen na een geslaagde `enforce` of beheercall | Zie S2 | U | B10, `cmt:937` |

Geen test van Crossmint toont een controle die recipient-guard in `enforce` mist. Hun extra functies (plafond, reset-venster, vervaldatum) staan bij ons bewust buiten v0.1 of lopen via OZ (`spending_limit`, `valid_until`).

---

## Beslissingen

### 2026-11-29: soroban-sdk 28 en stellar-accounts 0.8.0

- **Keuze:** de workspace gebruikt `soroban-sdk = "=28.0.0"` ([Cargo.toml](Cargo.toml)). `contracts/recipient-guard` krijgt `stellar-accounts = "=0.8.0"`. Allebei zijn exact gepind.
- **Waarom 28.0.0:**
  - stellar-accounts 0.8.0 declareert `soroban-sdk = "28.0.0"` (`@v0.8.0:Cargo.toml:60`).
  - De lockfile van OZ op die tag resolvet naar 28.0.0 (`@v0.8.0:Cargo.lock:2461-2462`).
  - Op crates.io bestaat geen andere 28.x-release.
- **Waarom stellar-accounts 0.8.0:**
  - Het is de laatste release en geaudit (§8).
  - smart-account-kit raadt deze build aan voor nieuwe wallets en kan ervoor tekenen (preimage-v1, §7).
  - SDK 29 kan niet samen met stellar-accounts in één lockfile (OZ#972).
- **Verworpen alternatieven:**
  - SDK 29 houden en de interface zelf nabouwen. Dan gebruiken we geen geaudite code, en moeten we de types handmatig gelijk houden.
  - Wachten op SDK 30 (OZ#995). Daarvoor is nog geen release of datum bekend.
- **Upgraden** pas als OZ een stellar-accounts-versie voor SDK 30 uitbrengt.
- **Status:**
  - `stellar contract build` en `cargo test` slagen op deze versies.
  - De crate wordt nog niet gebruikt. Daarom geeft de build de waarschuwing ``unused dependency `stellar-accounts` ``.
  - `MuxedAddress` is in SDK 28.0.0 identiek aan 29.0.1 (`diff` van `muxed_address.rs`: geen verschil). De `sdk29:`-verwijzingen in §9 gelden dus ook voor 28.0.0.

## Gevolgen voor recipient-guard

1. **Dependency.** Opgelost, zie "Beslissingen": SDK `=28.0.0` en stellar-accounts `=0.8.0`. We gebruiken de `Policy`-trait en de types (`ContextRule`, `Signer`) uit de crate zelf, en bouwen niets na.
2. **Signaturen** volgen §2: `enforce(e, Context, Vec<Signer>, ContextRule, Address)`, `install(e, AccountParams, ContextRule, Address)`, `uninstall(e, ContextRule, Address)`. Geen `can_enforce`.
3. **Storage** per `(smart_account, context_rule.id)`, net als spending_limit. Persistent, met TTL-verlenging. `install` geeft een fout bij dubbele installatie, `uninstall` geeft een fout als de policy niet geïnstalleerd is.
4. **`smart_account.require_auth()`** in `enforce`, `install`, `uninstall` en in elke functie die de allowlist beheert.
5. **HARDE EIS: de policy controleert zelf dat `authenticated_signers` niet leeg is.**
   - Is de set leeg, dan panic met een eigen foutcode, net als spending_limit (`@v0.8.0:packages/accounts/src/policies/spending_limit.rs:243-245`).
   - Waarom: krijgt een rule een policy, dan doet de account géén "alle signers"-check meer (st:358-364). Zonder deze check kan een rule met alleen recipient-guard een betaling naar een goedgekeurde ontvanger autoriseren **zonder handtekening** (OZ#975).
   - De waarschuwing hierover (OZ#998) is niet gemerged en staat niet in 0.8.0. We mogen er dus niet op vertrouwen dat integrators dit weten.
   - Combineren met `simple_threshold` blijft nodig als een rule meer dan één signer moet eisen. Dat vervangt deze check niet.
   - Er komt een test voor met een lege signer-set.
6. **Ontvanger uitpakken.** Accepteer alleen `Context::Contract` met `fn_name == "transfer"`. Lees `args.get(1)` met `MuxedAddress::try_from_val` en daarna `.address()`, en vergelijk het `Address` met de allowlist. Faal gesloten bij elke andere vorm. Let op: in spending_limit wordt een andere functie op dezelfde token ook geweigerd (`NotAllowed`), dus `approve` en `transfer_from` zijn dan niet mogelijk.
7. **Vastzetten op token.** spending_limit eist een `CallContract`-rule zodat de policy aan één token hangt. Voor recipient-guard ligt hetzelfde voor de hand. Een `Default`-rule zou ook andere contracten bereiken, en die "transfer"-functies kunnen een andere betekenis hebben.
8. **Rule-keuze ligt bij de caller.** De caller (de agent) kiest zelf welke rule geldt. recipient-guard beschermt alleen als de agent-signer **uitsluitend** in rules met recipient-guard zit. Een signer in `AuthPayload` die niet bij de gekozen rule hoort, geeft `UnauthorizedSigner`. Andere permissieve rules (zoals `Default` zonder policies) moeten de agent-key dus niet bevatten.
9. **Autorisatie, geen uitvoering.** `enforce` ziet de opgegeven call tijdens `__check_auth`, niet de uitvoering (OZ#908). Voor een stateless allowlist is dat geen probleem. Voor een toekomstige teller of delay wel.
10. **Foutcodes** in 3900–3999 (gereserveerd voor externe policies, `@v0.8.0:Architecture.md:261-266`).
11. **Events** klein houden. Niet de volledige `Context` meesturen, want OZ#852 laat zien dat je dan de event-limiet kunt overschrijden. Main gebruikt `EnforcedContext`. Een eigen variant is aan ons.
12. **Combineren met spending_limit.** Max 5 policies per rule, dus recipient-guard + spending_limit + simple_threshold op één rule past.
13. **Testen.** v0.8.0 heeft geen `testutils`. De harness uit OZ#998 is nog niet gemerged, dus tests met de echte `__check_auth` moeten we voorlopig zelf opzetten (zie `@v0.8.0:packages/accounts/src/smart_account/test/auth_entries.rs`).
14. **Client.** smart-account-kit 0.11.0 ondersteunt v0.8.0-wallets (preimage-v1) en custom policy-`installParams` als `xdr.ScVal` (CHANGELOG 0.10.0). Muxed `W…`-ontvangers kunnen al binnenkomen.

## Open vragen

1. ~~Welke SDK-route?~~ Beslist: SDK 28 met stellar-accounts 0.8.0 (zie "Beslissingen").
2. **Muxed contract-adressen op protocol 30 testen op testnet.**
   - Werkt `MuxedAddress::try_from_val` met `.address()` uit een contract dat met SDK 28 is gebouwd, op een `W…`-adres (CAP-84)? De SDK-28-doc zegt nog dat muxed contract-adressen niet bestaan.
   - Testnet draait protocol 30.
   - Testplan: een SAC-`transfer` naar een muxed contract-adres via een smart account met recipient-guard. Verwacht: het onderliggende `C…`-adres wordt tegen de allowlist gecontroleerd.
2b. **Gedrag van OZ#957/#908 voor een later plafond per ontvanger.**
   - Bedragen worden geboekt tijdens `__check_auth`, dus bij autorisatie, niet bij uitvoering.
   - Komt er later een plafond per ontvanger (een teller per `(smart_account, rule, ontvanger)`), dan telt een geautoriseerde transfer die nooit wordt uitgevoerd tóch mee.
   - Te beslissen: accepteren en documenteren zoals OZ, of het plafond anders opzetten.
   - Ook te bepalen: hoe herstel werkt (reset via uninstall/install, of een eigen functie).
3. Accepteert de SAC op protocol 30 een muxed contract-adres als `to`? Niet gevonden.
4. Hoe zijn de `args` in een `Context` precies gecodeerd als de caller een muxed `to` meegeeft: komt die als `MuxedAddressObject` in `__check_auth`? Verwacht wel, gezien `sdk29:muxed_address.rs:138-152`, maar niet geverifieerd.
5. Waarom is OZ#957 gesloten zonder merge? Geen reden te vinden. OZ#908 staat nog open.
6. Wordt OZ#998 (Security Warning + testutils) gemerged vóór een v0.9.0, en zit het dan in een audit?
7. Moet recipient-guard ook `transfer_from` en `approve` afvangen of juist toestaan? Bij spending_limit worden die geweigerd.
8. Moet de allowlist te beheren zijn via een eigen functie (met `smart_account.require_auth()`) of alleen via uninstall/install? OZ heeft geen officieel update-mechanisme voor policy-parameters (wens in OZ#514). spending_limit heeft zijn eigen `set_spending_limit`.
9. Valt een delay voor nieuwe ontvangers binnen scope? OZ heeft alleen `delay_ledgers` in `social_recovery` (main, niet geaudit) als voorbeeld van dat patroon.
10. Wordt de kanttekening bij de audit (OZ#868 niet in git-snapshot `a5bd8cb`, wel genoemd in het rapport) nog relevant? Alleen als we op de digest-code willen leunen.
