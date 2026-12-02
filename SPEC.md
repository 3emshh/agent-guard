# SPEC: recipient-guard v0.1

Status: concept, 2026-11-30. Logica, laag-U- en laag-I-tests staan er; alle tests zijn groen. Niet geaudit.
Basis: `stellar-accounts = "=0.8.0"`, `soroban-sdk = "=28.0.0"` (zie NOTES.md, "Beslissingen").
Verwijzingen als `st:327-352` en `@v0.8.0:...` volgen de notatie uit NOTES.md.

---

## 1. Doel en buiten scope

### Doel

`recipient-guard` is een policy-contract voor OpenZeppelin smart accounts op Stellar. Het implementeert de `Policy`-trait uit stellar-accounts 0.8.0.

De policy hangt aan een context rule van het type `CallContract(token)`. Onder die rule tekent een AI-agent. De agent mag met die rule maar één ding: `transfer` aanroepen op dat token, naar een ontvanger die op de allowlist van die rule staat.

Een ontvanger die de eigenaar later toevoegt, wordt pas actief na een wachttijd (`delay_ledgers`). In die tijd kan de eigenaar een kwaadaardige of per ongeluk getekende toevoeging weer verwijderen.

Eén gedeployed policy-contract kan door veel smart accounts en rules tegelijk gebruikt worden. Alle opslag is per `(smart_account, context_rule_id)` gescheiden.

### Buiten scope voor v0.1

- Pauzeknop (v0.2).
- Plafond per ontvanger of per periode (v0.3). Voor een bedraglimiet nu: combineer met OZ `spending_limit` op dezelfde rule.
- Controle van de rules van een account op de integrator-eisen uit §2. Het contract kan dat niet zelf. Daarvoor is er een aparte tool, buiten het contract: [tools/guard-check/](tools/guard-check/README.md), een Node-CLI die alleen leest (NOTES §12.12).
- Andere tokenfuncties dan `transfer`: `approve`, `transfer_from`, `burn` en alle andere worden geweigerd.
- Andere contracten dan het token van de rule.
- Rules van het type `Default`, `CreateContract` of `CreateContractExternalRef`.
- De wachttijd wijzigen na installatie. Dat kan alleen via uninstall en daarna opnieuw install.
- Een eigen vervaldatum. Wil de eigenaar de agent maar tijdelijk laten betalen, dan zet hij `valid_until` op de context rule (een ledger-sequence, NOTES §4). Na die ledger weigert de account elke context onder die rule.
- Een eigen admin of een upgrade-functie op het policy-contract. Het contract is na deploy onveranderlijk.
- Mainnet en echte fondsen. Alleen testnet.

---

## 2. Dreigingsmodel

### Rollen

| Rol | Wat | Mag |
|---|---|---|
| Eigenaar | Signer(s) in een admin-rule van de smart account (bijv. `Default` of `CallContract(policy)`) | Policy installeren en verwijderen, ontvangers toevoegen en verwijderen |
| Agent | Signer die **alleen** in de `CallContract(token)`-rule met recipient-guard zit | `transfer` van het token naar een actieve ontvanger |
| Iedereen | Elk adres | Lijst, status en wachttijd opvragen (alleen lezen) |

### Wat de policy afdwingt bij elke agent-betaling

1. Er is minstens één geauthenticeerde signer (zie hieronder, OZ#975).
2. De call is `transfer` op precies het token van de rule.
3. `from` is de smart account zelf.
4. Het bedrag is groter dan 0.
5. De ontvanger staat **exact** op de lijst (adres én sub-nummer, zie §3.3) en de wachttijd is voorbij.

### Gestolen agentsleutel of prompt injection

De aanvaller kan precies doen wat de agent mag. Meer niet.

- **Wel mogelijk:** het token naar een **actieve** ontvanger sturen, met elk bedrag tot het volledige saldo. v0.1 heeft geen plafond. Wil de eigenaar dat beperken, dan moet `spending_limit` op dezelfde rule (max 5 policies per rule, dus dat past).
- **Niet mogelijk:**
  - Naar een adres buiten de lijst betalen, of naar een wachtende ontvanger.
  - Naar een goedgekeurd beursadres betalen met een ander sub-nummer (muxed id). Dat zou anders geld op de beursrekening van de aanvaller zetten.
  - Een ander token of een andere functie gebruiken (`approve`, `transfer_from`, `burn`).
  - Zelf een ontvanger toevoegen, de wachttijd overslaan of de policy verwijderen.

### Waarom de agent de beheerfuncties niet kan aanroepen

Elke beheerfunctie (`add_recipient`, `remove_recipient`) begint met `smart_account.require_auth()`, net als `install` en `uninstall`. Daardoor moet de smart account de call autoriseren via `__check_auth`. De context die de account dan ziet, is `Contract { contract: <policy-adres>, fn_name: "add_recipient", ... }`.

De agent moet per context zelf een rule kiezen (`AuthPayload.context_rule_ids`, st:629-689). De account valideert eerst elke context tegen de gekozen rule en controleert pas daarna de signers (NOTES §12.5). Er zijn twee mogelijkheden, en beide falen:

1. **De agent kiest de token-rule.** Die rule heeft type `CallContract(token)`. Dat type matcht alleen contexts op het token-adres, niet op het policy-adres. De account weigert de context met `UnvalidatedContext` (3002, st:349).
2. **De agent kiest een andere rule** (bijv. de admin-rule). De agentsleutel zit niet in die rule.
   - Heeft die rule **geen** policies, dan moeten al haar signers getekend hebben. De eigenaar ontbreekt, dus `UnvalidatedContext` (3002, st:356-362).
   - Heeft die rule **wel** een policy, dan slaagt de context-validatie. Daarna moet elke signer in `AuthPayload` bij een gekozen rule horen. De agentsleutel hoort er niet bij, dus `UnauthorizedSigner` (3016, st:666-671).

Hetzelfde geldt voor calls op de smart account zelf, zoals `add_context_rule`, `add_policy` of `remove_policy`. Die contexts staan op het account-adres en matchen de token-rule ook niet.

Als tweede laag laat `enforce` alleen `transfer` op het token door. Zelfs als een context de token-rule zou bereiken, kan dat nooit een beheercall zijn.

**Voorwaarde:** dit klopt alleen als de agentsleutel in **geen enkele andere rule** van de account zit, ook niet in een `Default`-rule. De policy kan dat niet zelf controleren, dus de integrator moet het garanderen (NOTES "Gevolgen" #8).

### Harde eisen aan de integrator

recipient-guard kan de configuratie van de account niet zien. Deze eisen moet de integrator daarom zelf waarmaken. De README neemt ze letterlijk over.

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

### Waar de wachttijd tegen beschermt, en waar niet

De wachttijd beschermt **alleen het `add_recipient`-pad**. Elke andere manier om de lijst te veranderen werkt meteen.

- **Wel:** een eigenaar die per ongeluk een toevoeging tekent. Bijvoorbeeld door phishing, een gehackte frontend, of een agent (via prompt injection) die de eigenaar vraagt "keur dit adres even goed". Het `RecipientAdded`-event gaat meteen uit. De eigenaar heeft `delay_ledgers` lang de tijd om `remove_recipient` te doen.
- **Niet:** een gestolen eigenaarsleutel. Met die sleutel kan de aanvaller de policy verwijderen of een nieuwe rule maken. Eigenaarssleutels moeten dus sterker beschermd zijn dan de agentsleutel.
- **Niet:** uninstall gevolgd door install met een nieuwe startlijst. De startlijst is meteen actief, want de eigenaar zet die zelf op. Een eigenaar die via phishing zo'n herinstallatie tekent, geeft de aanvaller dus meteen een actieve ontvanger, zonder wachttijd. Hetzelfde geldt voor een install op een nieuwe rule.
- **Niet:** een eigenaar die via phishing een verwijdering tekent: `remove_recipient`, `remove_policy`, of het verwijderen of wijzigen van de rule op de account. Dat gaat meteen in. Een verwijderde policy beschermt niets meer, en een rule zonder policies valt terug op de gewone signer-controle van de account.
- **Gevolg voor wallets:** een wallet moet deze handelingen duidelijk en apart tonen voordat de eigenaar tekent: install of uninstall van recipient-guard (met de volledige startlijst en wachttijd), `remove_policy`, rule-wijzigingen, en elk adres plus sub-nummer bij `add_recipient`. Een samengevoegde of onleesbare transactie mag de eigenaar niet zomaar tekenen.
- De wachttijd werkt alleen als iemand de events volgt. Monitoring valt buiten dit contract.

### Lege signerset (OZ#975)

Heeft een rule minstens één policy, dan controleert de account niet meer dat alle signers van de rule getekend hebben (st:358-364). Elke policy krijgt alleen de signers die echt getekend hebben. Een policy die `authenticated_signers` negeert, laat dan een betaling **zonder handtekening** toe.

recipient-guard weigert daarom een lege `authenticated_signers` met `NoSigners` (3903). Dit is een harde eis. De waarschuwing in OZ#998 is niet gemerged en staat niet in 0.8.0.

Heeft de agent-rule meer dan één signer en moeten er meerdere tekenen, dan moet de integrator `simple_threshold` toevoegen. recipient-guard eist maar één signer. Meer signers in `authenticated_signers` zijn toegestaan; er is geen bovengrens (OZ v0.5.0 L-06, T08).

### Autorisatie, geen uitvoering (OZ#908)

`enforce` draait tijdens `__check_auth`. Het ziet de **opgegeven** call, niet de uitvoering. Voor recipient-guard is dat geen probleem: de policy houdt geen teller bij en wijzigt in `enforce` alleen de TTL. Een geautoriseerde transfer die nooit wordt uitgevoerd, laat geen sporen na. Dit verandert zodra er een plafond komt (v0.3).

---

## 3. Functies

### 3.1 Types

```rust
#[contracttype]
pub struct Recipient {
    pub address: Address,
    pub id: Option<u64>,      // None = alleen niet-muxed betalingen; Some(n) = alleen sub-nummer n
}

#[contracttype]
pub struct RecipientGuardParams {          // Policy::AccountParams
    pub delay_ledgers: u32,
    pub recipients: Vec<Recipient>,        // startlijst, meteen actief
}

#[contracttype]
pub enum RecipientStatus {
    NotListed,
    Pending(u32),                          // active_from
    Active,
}
```

### 3.2 Constanten

| Naam | Waarde | Reden |
|---|---|---|
| `MAX_RECIPIENTS` | 20 | Actief en wachtend samen. Houdt de entry klein en `enforce` goedkoop. |
| `MAX_DELAY_LEDGERS` | 518_400 | ~30 dagen bij ~5 s per ledger. Gelijk aan de TTL-verlenging. |
| `DAY_IN_LEDGERS` | 17_280 | Zoals spending_limit. |
| `TTL_EXTEND_TO` | 30 × `DAY_IN_LEDGERS` | Zoals spending_limit (`@v0.8.0:.../spending_limit.rs:152-154`). |
| `TTL_THRESHOLD` | 29 × `DAY_IN_LEDGERS` | Idem. |

### 3.3 Hoe een ontvanger gematcht wordt

1. Lees `args[1]` met `MuxedAddress::try_from_val`. Dat werkt voor een gewoon adres en voor een muxed adres (NOTES §9).
2. Bouw de sleutel `Recipient { address: to.address(), id: to.id() }`.
3. Zoek die sleutel **exact** op in de lijst.

Gevolg:

| Lijstregel | Betaling naar `A` | Betaling naar muxed `(A, 5)` | Betaling naar muxed `(A, 6)` |
|---|---|---|---|
| `(A, None)` | toegestaan | geweigerd | geweigerd |
| `(A, Some(5))` | geweigerd | toegestaan | geweigerd |

Wil de eigenaar zowel `A` als `(A, 5)` toestaan, dan zijn dat twee lijstregels.

Een ontvanger is **actief** als `e.ledger().sequence() >= active_from`. Op ledger `active_from` zelf is hij dus al actief.

### 3.4 Policy-trait

#### `enforce(e, context: Context, authenticated_signers: Vec<Signer>, context_rule: ContextRule, smart_account: Address)`

- **Autorisatie:** `smart_account.require_auth()`. De smart account is hier zelf de aanroeper (vanuit `__check_auth`), dus dat lukt alleen via de account.
- **Gedrag**, in deze volgorde. De eerste controle die faalt, bepaalt de fout.

| # | Controle | Fout |
|---|---|---|
| 1 | `smart_account.require_auth()` | host-authfout |
| 2 | `authenticated_signers` is niet leeg | `NoSigners` (3903) |
| 3 | Er is data voor `(smart_account, context_rule.id)` | `NotInstalled` (3900) |
| 4 | `context_rule.context_type` is `CallContract(token)` | `NotAllowed` (3904) |
| 5 | `context` is `Context::Contract` met `contract == token` | `NotAllowed` (3904) |
| 6 | `fn_name == "transfer"` | `NotAllowed` (3904) |
| 7 | `args.len() == 3` | `NotAllowed` (3904) |
| 8 | `args[0]` decodeert als `Address` en is gelijk aan `smart_account` | `NotAllowed` (3904) |
| 9 | `args[2]` decodeert als `i128` | `NotAllowed` (3904) |
| 10 | bedrag `> 0` | `InvalidAmount` (3905) |
| 11 | `args[1]` decodeert als `MuxedAddress` | `NotAllowed` (3904) |
| 12 | `Recipient { address, id }` staat op de lijst | `RecipientNotAllowed` (3906) |
| 13 | ontvanger is actief (`sequence >= active_from`) | `RecipientPending` (3907) |
| 14 | TTL verlengen: de entry, en de contract-instance plus WASM-code van recipient-guard (§4) | - |

- Controle 8: normaal vraagt een token alleen `from.require_auth()`, dus `from` is altijd de account. De check is een extra laag tegen een token dat de auth van iemand anders vraagt.
- Controle 4: `install` weigert al andere rule-types. De check blijft, zodat `enforce` niet op `install` hoeft te vertrouwen.
- **Events:** geen. Het token geeft zelf al een transfer-event.
- `i128::MAX` is toegestaan (geen plafond in v0.1).

#### `install(e, install_params: RecipientGuardParams, context_rule: ContextRule, smart_account: Address)`

- **Autorisatie:** `smart_account.require_auth()`.
- **Gedrag:**
  1. `context_rule.context_type` moet `CallContract(target)` zijn, anders `OnlyCallContractAllowed` (3902).
  2. `target` is niet `smart_account` en niet het adres van recipient-guard zelf, anders `InvalidRuleTarget` (3914). Reden: §2, integrator-eis 5.
  3. Er mag nog geen data zijn voor `(smart_account, context_rule.id)`, anders `AlreadyInstalled` (3901).
  4. `1 <= delay_ledgers <= MAX_DELAY_LEDGERS`, anders `InvalidDelay` (3910).
  5. `recipients.len() <= MAX_RECIPIENTS`, anders `TooManyRecipients` (3911).
  6. Per element van de startlijst, in volgorde: eerst decoderen als `Recipient`, anders `NotAllowed` (3904); dan geen dubbele, anders `DuplicateRecipient` (3912). Het eerste element dat faalt, bepaalt de fout: `[X, X, <geen Recipient>]` geeft 3912, `[<geen Recipient>, X, X]` geeft 3904.
  7. Elke ontvanger krijgt `active_from = e.ledger().sequence()`, en is dus meteen actief.
  8. Opslaan en TTL zetten. Een lege startlijst is toegestaan. Met een lege lijst wordt elke transfer geweigerd (`RecipientNotAllowed`, 3906). Een toestand "geen lijst = alles mag" bestaat niet.
- **Event:** `RecipientGuardInstalled`.

#### `uninstall(e, context_rule: ContextRule, smart_account: Address)`

- **Autorisatie:** `smart_account.require_auth()`.
- **Gedrag:** is er geen data voor `(smart_account, context_rule.id)`, dan `NotInstalled` (3900). De trait eist dat `uninstall` dan panickt (`@v0.8.0:.../policies/mod.rs:128-130`). Anders wordt de hele entry verwijderd: lijst, wachtende ontvangers en wachttijd.
- **Begrensd en herstelbaar.** De account roept `uninstall` aan via `try_uninstall` en negeert het resultaat (`st:1039-1046`, `st:1376`). Een contractfout zoals `NotInstalled` blokkeert het verwijderen van een rule of policy dus niet. Een resource-fout wel (OZ v0.7.0 N-02). Daarom: geen lus, geen externe call, één `remove` van één begrensde entry (T43).
- **Beslissing (2026-11-29): `NotInstalled` blijft.** Idempotent stil slagen is overwogen en afgewezen. Het wijkt af van de trait, verbergt een verkeerde rule-ID en zou een `RecipientGuardUninstalled`-event geven voor iets dat nooit geïnstalleerd was (NOTES §12.2, punt 2).
- **Event:** `RecipientGuardUninstalled`.

### 3.5 Beheerfuncties

Beide hebben de vorm `fn(e, smart_account: Address, context_rule_id: u32, recipient: Recipient)`. Beide beginnen met `smart_account.require_auth()`. Is er geen data voor `(smart_account, context_rule_id)`, dan `NotInstalled` (3900).

#### `add_recipient`

1. `recipient` staat nog niet op de lijst (actief of wachtend), anders `RecipientAlreadyListed` (3908).
2. Er staan minder dan `MAX_RECIPIENTS` ontvangers op de lijst, anders `TooManyRecipients` (3911).
3. `active_from = sequence + delay_ledgers` met `checked_add`, bij overflow `MathOverflow` (3913).
4. Opslaan, TTL verlengen.
- **Event:** `RecipientAdded`.

#### `remove_recipient`

Werkt voor een **wachtende én een actieve** ontvanger. Werkt meteen, zonder wachttijd.

1. Niet op de lijst: `RecipientNotListed` (3909). Dit is de enige toestandsfout.
2. De vorige status bepalen op de huidige ledger: `Pending(active_from)` als `sequence < active_from`, anders `Active`.
3. Verwijderen, TTL verlengen.
- **Event:** `RecipientRemoved`, met de vorige status.

Na `remove_recipient` kan dezelfde ontvanger opnieuw worden toegevoegd. De wachttijd begint dan opnieuw.

**Beslissing (2026-11-29): één functie voor verwijderen en annuleren.**
Eerst waren er twee functies: `remove_recipient` (alleen actief) en `cancel_recipient` (alleen wachtend). Daardoor ontstond een race rond `active_from`. Een eigenaar die vlak voor `active_from` annuleerde, kon één ledger later `RecipientAlreadyActive` krijgen en moest het dan opnieuw proberen met `remove_recipient`. In die tussentijd kon de agent al betalen.
Nu is er één `remove_recipient` die in beide toestanden werkt. Een noodverwijdering slaagt dus altijd in één transactie, wat de status ook is. Wat de status was, staat in het event (`previous_status`). Daardoor zijn `cancel_recipient`, het event `RecipientCancelled` en de fout `RecipientAlreadyActive` vervallen.

### 3.6 Leesfuncties

Geen autorisatie. Is er geen data voor `(smart_account, context_rule_id)`, dan `NotInstalled` (3900). Verlengen de TTL zoals elke read (§4).

| Functie | Geeft terug |
|---|---|
| `get_recipients(e, smart_account, context_rule_id) -> Map<Recipient, u32>` | Alle ontvangers met hun `active_from` |
| `get_recipient_status(e, smart_account, context_rule_id, recipient) -> RecipientStatus` | `NotListed`, `Pending(active_from)` of `Active` |
| `get_delay_ledgers(e, smart_account, context_rule_id) -> u32` | De wachttijd |

---

## 4. Opslag en TTL

```rust
#[contracttype]
pub enum RecipientGuardStorageKey {
    AccountContext(Address, u32),          // (smart_account, context_rule_id)
}

#[contracttype]
pub struct RecipientGuardData {
    pub delay_ledgers: u32,
    pub recipients: Map<Recipient, u32>,   // ontvanger -> active_from
}
```

- **Persistent** storage, **één entry** per `(smart_account, context_rule_id)`. Zo zijn accounts en rules volledig van elkaar gescheiden, net als bij spending_limit (`@v0.8.0:.../spending_limit.rs:143-148`).
- De sleutelnaam `AccountContext(Address, u32)` is bewust gelijk aan die van de OZ-policies (`spending_limit`, `simple_threshold`, `weighted_threshold`), en heeft dus dezelfde XDR-vorm. Dat is veilig zolang recipient-guard een eigen contract met eigen opslag is; voeg je hem ooit samen met OZ-policycode in één contract, dan moet de sleutel een andere naam krijgen.
- Eén entry in plaats van één per ontvanger, omdat:
  - `uninstall` dan één entry wist, zonder aparte index;
  - lijst opvragen één read is;
  - er maar één TTL is die kan verlopen.
  - Met max 20 ontvangers blijft de entry klein (orde 1-2 KB), ver onder de limiet van 65.536 bytes.
- `Map` voorkomt dubbele ontvangers vanzelf.
- **TTL:** bij elke read en write: `extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND_TO)`. Een actieve agent houdt de entry dus levend.
- **TTL van het contract zelf:** bij elke geslaagde call die de entry verlengt (enforce, install, add_recipient, remove_recipient en de leesfuncties) ook `e.storage().instance().extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO)`. Dat verlengt de contract-instance en de WASM-code van recipient-guard, elk alleen als die `TTL_THRESHOLD` ledgers of minder over heeft (`soroban-env-host-28.0.2/src/storage.rs:627`; de doc in `soroban-sdk-28.0.0/src/storage.rs:609-624` zegt "below", maar de host vergelijkt met `<=`). Zonder dit archiveert het gedeelde contract na de start-TTL, ook als het dagelijks gebruikt wordt; elke account hangt dan van automatisch herstel af (AUDIT-FINDINGS-MAP rij 15, 51). Geen event. `uninstall` verlengt niet.
  - Wie betaalt: de eerste verlenging (van de start-TTL naar `TTL_EXTEND_TO`) betaalt normaal de eerste `install`, dus de eigenaar. Daarna betaalt de aanvulling de eerste geslaagde call nadat instance of code tot `TTL_THRESHOLD` is gezakt, van welke account ook. Meestal is dat een agentbetaling, onder x402 dus de facilitator. Na een stille periode kan dat tot ~29 dagen rent voor instance en WASM-code in één betaling zijn. Gaat de fee daardoor over het plafond van de facilitator, dan faalt de betaling veilig (`fee_exceeds_maximum`) en gaat er geen geld weg (NOTES §12.11).
- **Gearchiveerde entry:** wordt de entry 30 dagen niet gebruikt, dan wordt hij gearchiveerd. Sinds protocol 23 (CAP-0066) geldt dan (NOTES §11, "T37"):
  - Een gesimuleerde transactie zet de entry in haar restore-lijst. Het netwerk herstelt de entry automatisch, met de oude inhoud, vóórdat `enforce` draait. Daarna werkt `enforce` gewoon op de oude, volledige lijst.
  - Een transactie zonder restore-lijst faalt met `INVOKE_HOST_FUNCTION_ENTRY_ARCHIVED`. `enforce` draait dan niet en de betaling gaat niet door.
  - De indiener van de transactie (agent of relayer) betaalt de restore-rent.
  - Een gearchiveerde entry kan niet opnieuw worden aangemaakt, alleen hersteld. De lijst komt dus nooit leeg of als "niet geïnstalleerd" terug.
  - `active_from` is een ledger-nummer. Een wachtende ontvanger wordt na herstel actief op dezelfde ledger als zonder archivering.
- **Rule-ID's** worden door de account niet hergebruikt (`NextId` loopt alleen op, `@v0.8.0:.../smart_account/storage.rs:813-874`). Een nieuwe rule erft dus nooit de lijst van een oude. `uninstall` ruimt toch alles op.
- Wordt een rule verwijderd en panickt `uninstall` (bijv. `NotInstalled`), dan gaat de account door (`try_uninstall`, NOTES §2). Er blijft dan hooguit een wees-entry achter die vanzelf archiveert.

---

## 5. Events en foutcodes

### Events

Alle events gebruiken `#[contractevent]` en hebben `smart_account` en `context_rule_id` als topics. Er wordt nooit een volledige `Context` meegestuurd (event-grootte, OZ#852).

| Event | Data | Wanneer |
|---|---|---|
| `RecipientGuardInstalled` | `delay_ledgers: u32`, `recipients: Vec<Recipient>` | `install` |
| `RecipientGuardUninstalled` | - | `uninstall` |
| `RecipientAdded` | `recipient: Recipient`, `active_from: u32` | `add_recipient` |
| `RecipientRemoved` | `recipient: Recipient`, `previous_status: RecipientStatus` (altijd `Pending(active_from)` of `Active`, nooit `NotListed`) | `remove_recipient` |

`enforce` stuurt geen event.

**Monitoring.** Een `PolicyRemoved` van de account zonder `RecipientGuardUninstalled` in dezelfde transactie betekent dat `uninstall` faalde en er een wees-entry achterbleef (§4; Halborn-2025 §8.7, NOTES §12.3). Die entry is onschadelijk, maar wijst op een configuratiefout.

### Foutcodes

`#[contracterror] #[repr(u32)] pub enum RecipientGuardError`, in de range 3900–3999 die gereserveerd is voor externe policies (`@v0.8.0:Architecture.md:261-266`).

Elke fout gaat via `panic_with_error!` met een `RecipientGuardError`. Geen `panic!`, `unwrap()`, `expect()` of `assert!` op invoer of opgeslagen data. Een decodeerfout wordt dus altijd een foutcode uit deze tabel, nooit een host-trap. Dat geldt ook voor de elementen van `recipients` in `install`: de SDK controleert bij het decoderen van de parameters alleen dat het een `Vec` is, dus `install` leest de elementen met `try_iter` en geeft bij een element dat geen `Recipient` is `NotAllowed` (3904). Uitzondering: de argumenten zelf (zoals `recipient` in `add_recipient`) decodeert de SDK vóór onze code draait; een ongeldig argument faalt daar met een host-fout (Veridise "Write fuzzable Soroban contracts"; Scout `unsafe-unwrap`, `unsafe-expect`, `avoid-panic-error`, NOTES §12.4).

| Code | Naam | Betekenis |
|---|---|---|
| 3900 | `NotInstalled` | Geen data voor deze account en rule |
| 3901 | `AlreadyInstalled` | Tweede install op dezelfde account en rule |
| 3902 | `OnlyCallContractAllowed` | Install op een rule die geen `CallContract` is |
| 3903 | `NoSigners` | `authenticated_signers` is leeg |
| 3904 | `NotAllowed` | Verkeerde context, contract, functie, aantal args, `from`, of args die niet decoderen; een element van de startlijst dat geen `Recipient` is |
| 3905 | `InvalidAmount` | Bedrag ≤ 0 |
| 3906 | `RecipientNotAllowed` | Ontvanger staat niet (exact) op de lijst |
| 3907 | `RecipientPending` | Ontvanger staat op de lijst maar is nog niet actief |
| 3908 | `RecipientAlreadyListed` | Toevoegen van een ontvanger die al actief of wachtend is |
| 3909 | `RecipientNotListed` | Verwijderen van een onbekende ontvanger |
| 3910 | `InvalidDelay` | `delay_ledgers` is 0 of groter dan `MAX_DELAY_LEDGERS` |
| 3911 | `TooManyRecipients` | Meer dan `MAX_RECIPIENTS` ontvangers |
| 3912 | `DuplicateRecipient` | Dubbele ontvanger in de startlijst |
| 3913 | `MathOverflow` | `sequence + delay_ledgers` loopt over |
| 3914 | `InvalidRuleTarget` | Install op een `CallContract`-rule die mikt op de account zelf of op recipient-guard |

---

## 6. Testlijst

Elke regel krijgt minstens één test die moet **slagen** en één die moet **falen**. Een falende test controleert de exacte foutcode.

**Lagen:**
- **U (unit):** het policy-contract direct aanroepen in een test-`Env`, met `mock_all_auths` of gerichte `mock_auths`.
  - **Authfouten** asserten we met een aanroep zonder `try_` en `#[should_panic(expected = "Error(Auth, InvalidAction)")]`. Een `try_`-aanroep ziet bij een authfout alleen `Error(Context, InvalidAction)`, dus daarmee controleren we alleen dát de call faalt en wat er daarna nog in de opslag staat (NOTES §12.8).
- **I (integratie):** een echte smart account uit stellar-accounts 0.8.0, met de echte `__check_auth`, ed25519-signers en recipient-guard op een `CallContract(token)`-rule. Een SAC als token. stellar-accounts 0.8.0 heeft geen `testutils` en OZ#998 is niet gemerged, dus deze harness bouwen we zelf (patroon: `@v0.8.0:packages/accounts/src/smart_account/test/auth_entries.rs`; aanpak §7.2).
  - **Exacte foutcodes** (3002, 3016, 3221, 3903, 3906, …) asserten we via `env.try_invoke_contract_check_auth`, met een getekende `AuthDigestPreimage`-digest.
  - Een end-to-end-call met `set_auths` geeft bij falen alleen een generieke fout: `Error(Auth, InvalidAction)` zonder `try_`, `Error(Context, InvalidAction)` met `try_`. De echte code staat dan alleen in de diagnostische log. Die route gebruiken we voor wat `__check_auth` alleen niet laat zien: saldi, opslag en events na een echte call (beheercalls, T42-T46), en een betaling waarvan de host de context zelf bouwt (T03) (NOTES §12.5, §12.8).

`A` = account, `R` = rule, `T` = token van de rule, `X`, `Y` = ontvangers.

### 6.1 Aanvalslijst

| ID | Regel | Moet slagen | Moet falen | Laag |
|---|---|---|---|---|
| T01 | Niet-goedgekeurd adres | `transfer` naar actieve `X`; lijst `[X, Y]`: `transfer` naar `X` én naar `Y` | `transfer` naar `Y` (niet op lijst) → 3906 | U + I |
| T02 | Actief vóór de wachttijd | `X` toegevoegd op ledger `s`; `transfer` op ledger `s + delay` | `transfer` op ledger `s + delay - 1` → 3907 | U + I |
| T03 | Muxed adres | Lijst `(X, None)`: naar `X`. Lijst `(X, Some(5))`: naar muxed `(X, 5)` | Lijst `(X, None)`: naar muxed `(X, 5)` → 3906. Lijst `(X, Some(5))`: naar muxed `(X, 6)` → 3906 en naar `X` → 3906 | U + I (I: muxed G-adressen, ook end-to-end; muxed contract-adressen alleen op testnet, §7.1) |
| T04 | Andere functie | `transfer` op `T` | `approve`, `transfer_from`, `burn` op `T` → 3904 | U + I |
| T05 | Ander token | `transfer` op `T` | U: context met `contract = T2` → 3904. I: `transfer` op `T2` met de agent-rule wordt door de account geweigerd | U + I |
| T06 | Bedrag | bedrag `1` en `i128::MAX` | bedrag `0`, `-1`, `i128::MIN` → 3905 | U |
| T07 | Agent die zelf een ontvanger toevoegt | Eigenaar (admin-rule) roept `add_recipient` aan | Agent tekent `add_recipient` met de token-rule → 3002 `UnvalidatedContext`; agent kiest een admin-rule zonder policies → 3002; agent kiest een admin-rule mét een policy → 3016 `UnauthorizedSigner`. Ook `remove_recipient`, `uninstall` en `install` direct op recipient-guard, en `remove_policy` op de account | I |
| T08 | Signerset | `enforce` met één signer; met twee signers; met alleen een andere signer van de rule dan de agent (integrator-eis 4) | U: `enforce` met lege `authenticated_signers` → 3903. I: rule met signers + recipient-guard, transfer zonder handtekening → geweigerd | U + I |
| T09 | Scheiding tussen accounts | `X` op lijst van `(A, R)`: transfer vanuit `A` | Zelfde rule-ID, account `B` zonder `X` → 3906 (of 3900 als `B` niet geïnstalleerd is) | U |
| T10 | Scheiding tussen rules | `X` op `(A, R1)`: transfer via `R1` | `X` niet op `(A, R2)`: transfer via `R2` → 3906 | U |
| T11 | Scheiding bij beheer | `A` beheert zijn eigen lijst | `add_recipient(B, R, X)` met alleen auth van `A` → authfout | U |
| T12 | Uninstall | Na uninstall is de opslag weg | Daarna `enforce`, `get_recipients`, `add_recipient` → 3900; tweede uninstall → 3900; uninstall zonder auth van `A` → authfout; dezelfde call via `try_` faalt en de lijst en wachttijd zijn daarna volledig intact | U |
| T13 | Herinstallatie | Herinstall met startlijst `[Y]`: `Y` meteen actief | Oude actieve `X` en oude wachtende `Z` → 3906 na herinstall | U |
| T14 | Geannuleerde ontvanger | `remove_recipient(X)` tijdens de wachttijd slaagt | `transfer` naar `X` na afloop van de oorspronkelijke wachttijd → 3906 | U |
| T15 | Maximum ontvangers | 20 ontvangers (startlijst of via add) | 21e via `add_recipient` → 3911; startlijst van 21 → 3911 | U |
| T16 | Andere `from` | `transfer(from = A, ...)` | `transfer(from = B, ...)` in een context voor `A` → 3904; muxed `from = (A, 1)` → 3904 | U |

### 6.2 Enforce: overige regels

| ID | Regel | Moet slagen | Moet falen | Laag |
|---|---|---|---|---|
| T17 | Niet geïnstalleerd | `enforce` na install | `enforce` zonder install → 3900 | U |
| T18 | Auth van de account | `enforce` met auth van `A` | `enforce` zonder auth van `A` → authfout | U |
| T19 | Contexttype | `Context::Contract` | `Context::CreateContractHostFn` / `CreateContractWithCtorHostFn` → 3904; `enforce` met een `context_rule` van type `Default` (controle 4) → 3904 | U |
| T20 | Vorm van de args | 3 args met juiste types | 2 args, 4 args → 3904; `to` is een `i128` → 3904; `amount` is een `Address` → 3904; `from` is geen `Address` → 3904 | U |
| T21 | Volgorde van controles | - | Lege signers én onbekende ontvanger → 3903 (niet 3906); `approve` met bedrag 0 → 3904 (niet 3905); lege signers zonder install → 3903 (niet 3900); `approve` zonder install → 3900 (niet 3904); bedrag 0 naar onbekende ontvanger → 3905 (niet 3906); bedrag 0 met `to` als `i128` → 3905 (niet 3904); zonder auth van `A` met lege signers → authfout (niet 3903) | U |

### 6.3 Install

| ID | Regel | Moet slagen | Moet falen | Laag |
|---|---|---|---|---|
| T22 | Rule-type | Install op `CallContract(T)` | Install op `Default` en `CreateContract` → 3902; install op `CallContract(A)` (de account zelf) en op `CallContract(<recipient-guard>)` → 3914; `Default`-rule op al geïnstalleerde `(A, R)` met `delay = 0` → 3902 (niet 3901 of 3910); `CallContract(A)` op al geïnstalleerde `(A, R)` → 3914 (niet 3901) | U |
| T23 | Dubbele install | Eerste install | Tweede install op `(A, R)` → 3901; tweede install met `delay = 0` → 3901 (niet 3910) | U |
| T24 | Wachttijd | `delay = 1` en `delay = 518_400` | `delay = 0` en `delay = 518_401` → 3910; `delay = 0` met 21 ontvangers → 3910 (niet 3911) | U |
| T25 | Startlijst | Lege lijst; 20 unieke ontvangers; `(X, None)` en `(X, Some(5))` samen | Dubbele `(X, None)` → 3912; lege lijst: `transfer` naar elk adres → 3906; 21 ontvangers met een dubbele → 3911 (niet 3912); een element dat geen `Recipient` is → 3904 | U |
| T26 | Startlijst meteen actief | `transfer` naar startontvanger op de install-ledger | - (falende kant gedekt door T02) | U |
| T27 | Auth bij install | Install met auth van `A` | Install zonder auth van `A` → authfout | U |

### 6.4 Beheer

| ID | Regel | Moet slagen | Moet falen | Laag |
|---|---|---|---|---|
| T28 | Toevoegen | `add_recipient` met auth: status `Pending(s + delay)` | Zonder auth → authfout; `X` al wachtend of actief → 3908 | U |
| T29 | Opnieuw toevoegen | Na `remove` (van een actieve of wachtende ontvanger): opnieuw toevoegen, nieuwe wachttijd vanaf nu | Transfer vóór de nieuwe `active_from` → 3907 | U |
| T30 | Ruimte na verwijderen | Lijst vol (20), `remove`, dan `add` slaagt | Lijst vol, `add` → 3911; lijst vol, `add` van een ontvanger die er al op staat → 3908 (niet 3911) | U |
| T31 | Verwijderen in beide toestanden | `remove_recipient` op actieve `X` (event `previous_status = Active`) en op wachtende `Y` (event `previous_status = Pending(active_from)`); daarna transfer naar `X` en `Y` → 3906 | Onbekend → 3909; twee keer dezelfde verwijderen → tweede keer 3909; zonder auth → authfout | U |
| T32 | Verwijderen rond `active_from` | Op ledger `active_from - 1`: remove slaagt, `previous_status = Pending(active_from)`. Op ledger `active_from` zelf: remove slaagt, `previous_status = Active`. Daarna in beide gevallen transfer → 3906 | - (geen toestandsfout mogelijk behalve 3909, gedekt door T31) | U |
| T33 | Beheer zonder install | - | `add_recipient`, `remove_recipient` op niet-geïnstalleerde `(A, R)` → 3900; `add_recipient` zonder auth en zonder install → authfout (niet 3900) | U |
| T34 | Overflow | `add_recipient` bij normale `sequence` | `delay = 518_400`, `add_recipient` op `sequence = u32::MAX - 10_000` (`sequence + delay` loopt over) → 3913. De testhost heeft daarvoor een verlaagde `max_entry_ttl` nodig (NOTES §12.8) | U |

### 6.5 Leesfuncties, events en TTL

| ID | Regel | Moet slagen | Moet falen | Laag |
|---|---|---|---|---|
| T35 | Status over tijd | `get_recipient_status`: `NotListed` → `Pending(n)` → `Active` (op ledger `n`); `get_recipients` en `get_delay_ledgers` kloppen | Leesfuncties op niet-geïnstalleerde `(A, R)` → 3900 | U |
| T36 | Events | install, uninstall, add en remove geven elk precies hun event, met de juiste topics en data (bij remove inclusief `previous_status`) | `enforce` geeft geen eigen event; een falende call geeft geen event | U |
| T37 | TTL | Na een **geslaagde** `enforce`, na elke geslaagde beheercall en na elke leesfunctie (`get_recipients`, `get_recipient_status`, `get_delay_ledgers`) is de TTL ≥ `TTL_THRESHOLD`. Een mislukte call wordt volledig teruggedraaid, dus daar wordt de TTL niet gecontroleerd. Entry verlopen (ledger voorbij de TTL zonder gebruik): de lijst leest met de oude inhoud, `transfer` naar `X` slaagt, `get_delay_ledgers` klopt | Entry verlopen: nooit `NotInstalled` en nooit een lege lijst; `transfer` naar `Y` (niet op lijst) → 3906 | U |
| T47 | TTL van instance en code | Na een geslaagde `install`, `add_recipient`, `remove_recipient`, leesfunctie en `enforce` (met de ledger zo ver vooruit dat de TTL onder `TTL_THRESHOLD` lag) zijn de TTL's van instance en code ≥ `TTL_THRESHOLD`. Op precies `TTL_THRESHOLD` wordt ook verlengd; één ledger erboven niet. Boven de drempel verandert er niets, en `uninstall` verlengt nooit. De `enforce` die verlengt, geeft geen event en telt drie rent-bumps (entry, instance, code) | - (een mislukte call wordt teruggedraaid, zoals bij T37) | U |
| T38 | Uninstall laat anderen ongemoeid | Na uninstall van `(A, R1)` werken `(A, R2)` en `(B, R1)` gewoon | - (falende kant gedekt door T12) | U |

**Over T37.** De SDK-28-testhost archiveert niet. Na de TTL leest een contract de oude waarde (probe van 2026-11-29, NOTES §11 B11). Dat lijkt op het netwerk na automatisch herstel. Het netwerkgeval zonder restore-lijst (`INVOKE_HOST_FUNCTION_ENTRY_ARCHIVED`, §4) is niet als unittest te dekken; dat hoort bij een testnet-test.

### 6.6 Combinaties met de account

| ID | Regel | Moet slagen | Moet falen | Laag |
|---|---|---|---|---|
| T39 | Meerdere contexts in één auth-entry | Twee transfers naar actieve `X` in één entry | `[transfer X, transfer Y]` met `Y` niet op de lijst → hele auth geweigerd; `[transfer X, call op ander contract]` → hele auth geweigerd | I |
| T40 | Rule verlopen (`valid_until`) | Transfer op ledger `valid_until` | Transfer op `valid_until + 1` → `UnvalidatedContext` van de account | I |
| T42 | Misconfiguratie: agentsleutel in een rule op recipient-guard (integrator-eis 1) | Karakterisering. Rule `M = CallContract(<recipient-guard>)` met de agentsleutel: agent tekent `add_recipient(A, R, X)` met `[M]` → slaagt, `X` wachtend. Agent tekent `uninstall(R)` en daarna `install(R, [Y])` met `[M]` → slaagt, `Y` meteen actief, transfer naar `Y` slaagt | Zelfde stappen zonder rule `M` → 3002 | I |
| T43 | Uninstall is herstelbaar | Eigenaar roept `uninstall` direct op recipient-guard aan; daarna slagen `remove_policy` en `remove_context_rule` op de account toch (`try_uninstall` vangt `NotInstalled` op) en gaat `PolicyRemoved` uit zonder `RecipientGuardUninstalled` | - (falende kant gedekt door T12) | I |
| T44 | Na `remove_policy` (integrator-eis 6) | Karakterisering. Na `remove_policy(recipient-guard)` op de agent-rule: agent betaalt naar `Y` (niet op de oude lijst) en doet `approve` → beide slagen | Vóór `remove_policy`: transfer naar `Y` → 3906, `approve` → 3904 | I |
| T45 | Rule-ID's worden niet hergebruikt | Na `remove_context_rule(R1)` krijgt een nieuwe rule een ID ≠ `R1` | `enforce` en leesfuncties op het nieuwe ID vóór install → 3900 | I |
| T41 | Samen met `spending_limit` op dezelfde rule | `add_recipient` en `remove_recipient` laten de history van `spending_limit` ongemoeid; transfer onder de limiet naar actieve ontvanger slaagt | Transfer boven de limiet naar actieve ontvanger → `SpendingLimitExceeded` (3221); transfer onder de limiet naar `Y` (niet op lijst) → 3906 | I |
| T46 | Echte installatie via de admin-rule | De eigenaar tekent `add_policy(R, recipient-guard, params)` end-to-end via de admin-rule met een echte handtekening (geen `as_contract`); daarna slaagt een transfer naar `X` | Daarna transfer naar `Y` (niet op lijst) → 3906 | I |

---

## 7. Open vragen

1. **Muxed contract-adressen (CAP-84) onder SDK 28.** Testnet draait protocol 30. Volgens de SDK-28-doc bestaan muxed contract-adressen niet. Werkt `MuxedAddress::try_from_val` + `.address()` / `.id()` op een `W…`-ontvanger? **Beantwoord (2026-11-30, testnet): ja, het werkt onder SDK 28.** De SAC accepteert een muxed contract-adres als `to`, en `to` komt in de `enforce`-context binnen als `ScAddress` type 5 (`muxedContract`). Met lijstregel `(C, Some(7))`: betaling naar `W…`(C, 7) geslaagd ([tx 4dd9eae2…](https://stellar.expert/explorer/testnet/tx/4dd9eae204bf696154d5f7f03b9436618a313c32558db24b491a466c3c4d3275)); naar `W…`(C, 8) en naar `C` zonder id → 3906 (enforce-simulatie). Details: NOTES §12.10 punt 4.
2. **Integratie-harness.** Zelf gebouwd voor T07, T08, T39-T46 en de I-kant van T01-T05. Overstappen op de `testutils` uit OZ#998 zodra die in een release zit. Aanpak (NOTES §12.5):
   - Testmodule `src/test/integration/` met eigen kleine testcontracten: een testaccount (`__check_auth` → `do_check_auth`, plus `impl SmartAccount`), een ed25519-verifier en wrappers om `simple_threshold` en `spending_limit`. Gebouwd naar het patroon van `@v0.8.0:packages/accounts/src/smart_account/test/auth_entries.rs:35-103` en `examples/multisig-smart-account/spending-limit-policy`. De OZ-voorbeelden zijn alleen `cdylib`, dus niet bruikbaar als dependency.
   - Dev-dependency `ed25519-dalek = "2"` (staat al in Cargo.lock via de testutils van soroban-sdk). Vaste sleutels voor eigenaar en agent.
   - SAC via `env.register_stellar_asset_contract_v2`. Rules via `env.as_contract(&account, || add_context_rule(...))`.
   - Signeren over de digest `AuthDigestPreimage { account, signature_payload, context_rule_ids }`, niet over de ruwe payload.
   - Licentie: stellar-contracts is MIT. Nemen we code letterlijk over, dan komt de MIT-melding van OpenZeppelin erbij.
   - Getest (2026-11-30): `install` binnen `as_contract(&account, …)` haalt zijn `require_auth`, want de account is de directe aanroeper. Volgorde van policies: zie NOTES §12.8, punt 3.
3. **Event bij elke betaling?** Nu niet, want het token geeft al een event. Heroverwegen als monitoring per rule nodig blijkt.
4. **Wachttijd wijzigbaar maken (v0.2?).** Verlengen kan meteen. Verkorten moet zelf de oude wachttijd volgen, anders kan een per ongeluk getekende verkorting de bescherming omzeilen.
5. **Geen plafond in v0.1.** Een gestolen agentsleutel kan het hele saldo naar één actieve ontvanger sturen. Advies in de README: combineer met `spending_limit`. Voor het plafond in v0.3 geldt de kanttekening van OZ#908 (NOTES open vraag 2b).
6. **Overstap naar stellar-accounts 0.9.** Daar verandert het event-formaat van OZ-policies (`EnforcedContext`, rule-ID als topic). recipient-guard heeft al geen enforce-event en zet de rule-ID al in de topics. Controleren of de trait gelijk blijft.
7. **Scout vóór v0.1 af is.** CoinFabrik Scout draaien op het contract. Twee meldingen zijn te verwachten en moeten schriftelijk verantwoord worden, niet weggedrukt: `dynamic-storage` (de `Map` in persistent storage, begrensd op 20, §3.2 en §4) en `soroban-version` (de bewuste pin op 28.0.0, CLAUDE.md). Mogelijk ook `dos-unbounded-operation` op de dubbelen-controle in `install`, terwijl de lengte al eerder is begrensd (NOTES §12.4).
8. **Fee-abstractie met het bewaakte token (eigen afleiding, geen bron).** OZ fee-abstractie werkt met `approve` + `transfer_from`. Onder de agent-rule weigert recipient-guard `approve` (3904). Een fee betalen in het bewaakte token kan dan waarschijnlijk niet; een ander fee-token of een andere rule is nodig. Niet geverifieerd: geen audit of document gevonden dat dit bevestigt (NOTES §12.7, N-12).

---

## 8. Auditgereedheid

Nodig als er ooit een externe audit komt. Bronnen: Audit Readiness Checklist van de Soroban Security Audit Bank (https://stellar.gitbook.io/scf-handbook/supporting-programs/audit-bank/audit-readiness-checklist) en NOTES §12.4.

- Dataflow-diagram met trust boundaries (eigenaar, agent, smart account, recipient-guard, token).
- Threat model in STRIDE-vorm, getoetst aan dat diagram. §2 is de basis.
- Laag-I-tests aanwezig en gedraaid (§6, §7.2).
- Rapport van een scantool (Scout, §7.7) met een herstelplan. **Status 2026-11-30: Scout kon niet draaien.** Scout 0.3.17 (geprobeerd in WSL Ubuntu 24.04) faalt bij het bouwen van `dylint_driver 4.1.2`, dat de branch `master` van rust-clippy zoekt; die heet nu `main`. Upstream-issue: https://github.com/CoinFabrik/scout-audit/issues/350 (open, geen fix). De Scout-fouttypes zijn wel handmatig nagelopen (NOTES §12.4). Opnieuw proberen zodra Scout een versie met een nieuwere dylint uitbrengt (NOTES §12.9).
- Mutatietesten met cargo-mutants 27.1.0 (2026-11-30, NOTES §12.9): op `contract.rs` 42 mutanten, 35 caught, 0 missed, 0 timeout, 7 unviable; op het hele pakket 46 mutanten, 39 caught, 0 missed, 0 timeout, 7 unviable. De unviable mutanten compileren niet (`Default::default()` voor Soroban-types zonder `Default`).
- De Audit Bank zelf staat alleen open voor projecten die door SCF gefinancierd zijn (5% co-payment, terug als critical, high en medium binnen 20 werkdagen zijn opgelost; NOTES §12.2, punt 4).
