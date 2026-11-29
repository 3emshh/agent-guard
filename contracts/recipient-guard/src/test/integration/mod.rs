//! Layer I (integration) tests from SPEC.md §6: a real stellar-accounts 0.8.0
//! smart account with the real `__check_auth`, real ed25519 signatures and a
//! Stellar Asset Contract as token. Test-only: nothing here is ever deployed
//! (everything sits behind `#[cfg(test)]`, so `stellar contract build` never
//! sees it).
//!
//! Provenance: `TestAccount`, `Ed25519Verifier` and the helpers `to_scval`,
//! `contract_fn`, `signature_payload` and `auth_entry` are adapted from
//! OpenZeppelin stellar-contracts v0.8.0,
//! `packages/accounts/src/smart_account/test/auth_entries.rs`. The policy
//! wrappers `SimpleThreshold` and `SpendingLimit` follow
//! `examples/multisig-smart-account/spending-limit-policy/src/contract.rs`.
//!
//! MIT License
//!
//! Copyright (c) 2024 OpenZeppelin
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy
//! of this software and associated documentation files (the "Software"), to deal
//! in the Software without restriction, including without limitation the rights
//! to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
//! copies of the Software, and to permit persons to whom the Software is
//! furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
//! AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
//! SOFTWARE.

extern crate std;

use core::cell::Cell;

use ed25519_dalek::{Signer as _, SigningKey};
use soroban_sdk::{
    auth::{Context, CustomAccountInterface},
    contract, contractimpl,
    crypto::Hash,
    testutils::{Address as _, Ledger},
    token::{StellarAssetClient, TokenClient},
    vec,
    xdr::{
        Hash as XdrHash, HashIdPreimage, HashIdPreimageSorobanAuthorization, InvokeContractArgs,
        Limits, ScVal, SorobanAddressCredentials, SorobanAuthorizationEntry,
        SorobanAuthorizedFunction, SorobanAuthorizedInvocation, SorobanCredentials, VecM, WriteXdr,
    },
    Address, Bytes, BytesN, Env, Error, IntoVal, Map, MuxedAddress, String, TryFromVal, Val, Vec,
};
use stellar_accounts::{
    policies::{
        simple_threshold::{self, SimpleThresholdAccountParams},
        spending_limit::{self, SpendingLimitAccountParams, SpendingLimitData},
        Policy,
    },
    smart_account::{
        add_context_rule, add_policy, do_check_auth, AuthDigestPreimage, AuthPayload, ContextRule,
        ContextRuleType, Signer, SmartAccount, SmartAccountError,
    },
    verifiers::{ed25519, Verifier},
};

use super::{account_address, transfer_ctx, DELAY, START};
use crate::{Recipient, RecipientGuard, RecipientGuardClient, RecipientGuardParams};

mod account;
mod policy;
mod smoke;

// ---------- test-only contracts ----------

#[contract]
pub struct TestAccount;

#[contractimpl]
impl CustomAccountInterface for TestAccount {
    type Error = SmartAccountError;
    type Signature = AuthPayload;

    fn __check_auth(
        e: Env,
        signature_payload: Hash<32>,
        signatures: AuthPayload,
        auth_contexts: Vec<Context>,
    ) -> Result<(), Self::Error> {
        do_check_auth(&e, &signature_payload, &signatures, &auth_contexts)
    }
}

#[contractimpl(contracttrait)]
impl SmartAccount for TestAccount {}

#[contract]
pub struct Ed25519Verifier;

#[contractimpl]
impl Verifier for Ed25519Verifier {
    type KeyData = BytesN<32>;
    type SigData = BytesN<64>;

    fn verify(e: &Env, hash: Bytes, key_data: BytesN<32>, sig_data: BytesN<64>) -> bool {
        ed25519::verify(e, &hash, &key_data, &sig_data)
    }

    fn canonicalize_key(e: &Env, key_data: BytesN<32>) -> Bytes {
        ed25519::canonicalize_key(e, &key_data)
    }

    fn batch_canonicalize_key(e: &Env, key_data: Vec<BytesN<32>>) -> Vec<Bytes> {
        ed25519::batch_canonicalize_key(e, &key_data)
    }
}

#[contract]
pub struct SimpleThreshold;

#[contractimpl]
impl Policy for SimpleThreshold {
    type AccountParams = SimpleThresholdAccountParams;

    fn enforce(
        e: &Env,
        context: Context,
        signers: Vec<Signer>,
        rule: ContextRule,
        account: Address,
    ) {
        simple_threshold::enforce(e, &context, &signers, &rule, &account)
    }

    fn install(e: &Env, params: SimpleThresholdAccountParams, rule: ContextRule, account: Address) {
        simple_threshold::install(e, &params, &rule, &account)
    }

    fn uninstall(e: &Env, rule: ContextRule, account: Address) {
        simple_threshold::uninstall(e, &rule, &account)
    }
}

#[contract]
pub struct SpendingLimit;

#[contractimpl]
impl Policy for SpendingLimit {
    type AccountParams = SpendingLimitAccountParams;

    fn enforce(
        e: &Env,
        context: Context,
        signers: Vec<Signer>,
        rule: ContextRule,
        account: Address,
    ) {
        spending_limit::enforce(e, &context, &signers, &rule, &account)
    }

    fn install(e: &Env, params: SpendingLimitAccountParams, rule: ContextRule, account: Address) {
        spending_limit::install(e, &params, &rule, &account)
    }

    fn uninstall(e: &Env, rule: ContextRule, account: Address) {
        spending_limit::uninstall(e, &rule, &account)
    }
}

#[contractimpl]
impl SpendingLimit {
    pub fn get_spending_limit_data(
        e: Env,
        context_rule_id: u32,
        account: Address,
    ) -> SpendingLimitData {
        spending_limit::get_spending_limit_data(&e, context_rule_id, &account)
    }
}

// ---------- keys ----------

/// An `External` ed25519 signer with its real private key.
pub struct Key {
    pub signer: Signer,
    sk: SigningKey,
}

impl Key {
    fn new(env: &Env, verifier: &Address, seed: u8) -> Self {
        let sk = SigningKey::from_bytes(&[seed; 32]);
        let public_key = Bytes::from_array(env, sk.verifying_key().as_bytes());
        Key {
            signer: Signer::External(verifier.clone(), public_key),
            sk,
        }
    }

    pub fn sign(&self, env: &Env, message: &BytesN<32>) -> Bytes {
        Bytes::from_array(env, &self.sk.sign(&message.to_array()).to_bytes())
    }
}

// ---------- world ----------

/// Starting token balance of the smart account.
pub const BALANCE: i128 = 1_000_000;
/// Fixed `signature_payload` for `try_invoke_contract_check_auth`.
const PAYLOAD: [u8; 32] = [7; 32];

pub struct World {
    pub env: Env,
    pub account: Address,
    pub sa: TestAccountClient<'static>,
    /// The rule's token (a SAC).
    pub token: Address,
    pub tok: TokenClient<'static>,
    /// A second SAC, never on any rule.
    pub token2: Address,
    /// The classic asset behind `token`, for trustlines.
    asset: soroban_sdk::xdr::Asset,
    /// recipient-guard.
    pub policy: Address,
    pub rg: RecipientGuardClient<'static>,
    pub threshold: Address,
    pub spending: Address,
    pub owner: Key,
    pub agent: Key,
    pub agent2: Key,
    pub stranger: Key,
    /// `Default` rule, owner only, no policies.
    pub admin: u32,
    nonce: Cell<i64>,
}

pub fn world() -> World {
    let env = Env::default();
    env.ledger().set_sequence_number(START);
    let account = env.register(TestAccount, ());
    let verifier = env.register(Ed25519Verifier, ());
    let policy = env.register(RecipientGuard, ());
    let threshold = env.register(SimpleThreshold, ());
    let spending = env.register(SpendingLimit, ());
    let issuer = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(issuer.clone());
    let (token, asset) = (sac.address(), sac.asset());
    let token2 = env.register_stellar_asset_contract_v2(issuer).address();

    // Minting is setup, not under test; afterwards auth is always enforced.
    env.mock_all_auths();
    StellarAssetClient::new(&env, &token).mint(&account, &BALANCE);
    StellarAssetClient::new(&env, &token2).mint(&account, &BALANCE);
    env.set_auths(&[]);

    let w = World {
        sa: TestAccountClient::new(&env, &account),
        tok: TokenClient::new(&env, &token),
        rg: RecipientGuardClient::new(&env, &policy),
        owner: Key::new(&env, &verifier, 1),
        agent: Key::new(&env, &verifier, 2),
        agent2: Key::new(&env, &verifier, 3),
        stranger: Key::new(&env, &verifier, 4),
        admin: 0,
        nonce: Cell::new(0),
        account,
        token,
        token2,
        asset,
        policy,
        threshold,
        spending,
        env,
    };
    let admin = w.add_rule(
        ContextRuleType::Default,
        None,
        &[&w.owner],
        Map::new(&w.env),
    );
    World { admin, ..w }
}

impl World {
    pub fn set_ledger(&self, seq: u32) {
        self.env.ledger().set_sequence_number(seq);
    }

    pub fn new_address(&self) -> Address {
        Address::generate(&self.env)
    }

    /// A fresh G address that can receive `token`: account entry plus an
    /// authorized trustline. Same steps as soroban-sdk's own test
    /// (`testutils/arbitrary.rs:1811`).
    /// shortcut: uses the SDK's `#[doc(hidden)]` `Env::host()` and
    /// `StellarAssetContract::asset()`; switch when the SDK offers a trustline helper.
    pub fn holder(&self) -> Address {
        use soroban_sdk::xdr::{
            AccountEntry, AccountEntryExt, Asset, LedgerEntry, LedgerEntryData, LedgerEntryExt,
            LedgerKey, LedgerKeyAccount, LedgerKeyTrustLine, ScAddress, SequenceNumber, Thresholds,
            TrustLineAsset, TrustLineEntry, TrustLineEntryExt, TrustLineFlags,
        };
        use std::rc::Rc;

        let address = account_address(&self.env);
        let ScAddress::Account(account_id) = ScAddress::from(&address) else {
            panic!("not an account address")
        };
        let add = |key: LedgerKey, data: LedgerEntryData| {
            let entry = LedgerEntry {
                data,
                last_modified_ledger_seq: 0,
                ext: LedgerEntryExt::V0,
            };
            self.env
                .host()
                .add_ledger_entry(&Rc::new(key), &Rc::new(entry), None)
                .unwrap();
        };
        add(
            LedgerKey::Account(LedgerKeyAccount {
                account_id: account_id.clone(),
            }),
            LedgerEntryData::Account(AccountEntry {
                account_id: account_id.clone(),
                balance: 0,
                flags: 0,
                home_domain: Default::default(),
                inflation_dest: None,
                num_sub_entries: 0,
                seq_num: SequenceNumber(0),
                thresholds: Thresholds([1; 4]),
                signers: VecM::default(),
                ext: AccountEntryExt::V0,
            }),
        );
        let asset = match self.asset.clone() {
            Asset::Native => TrustLineAsset::Native,
            Asset::CreditAlphanum4(a) => TrustLineAsset::CreditAlphanum4(a),
            Asset::CreditAlphanum12(a) => TrustLineAsset::CreditAlphanum12(a),
        };
        add(
            LedgerKey::Trustline(LedgerKeyTrustLine {
                account_id: account_id.clone(),
                asset: asset.clone(),
            }),
            LedgerEntryData::Trustline(TrustLineEntry {
                account_id,
                asset,
                balance: 0,
                limit: i64::MAX,
                flags: TrustLineFlags::AuthorizedFlag as u32,
                ext: TrustLineEntryExt::V0,
            }),
        );
        address
    }

    // ----- rules (setup, as the account itself, no signatures) -----

    /// `add_context_rule` run as the account. Policies in `policies` install
    /// here, so their `require_auth` is met by the account as direct invoker.
    pub fn add_rule(
        &self,
        context_type: ContextRuleType,
        valid_until: Option<u32>,
        signers: &[&Key],
        policies: Map<Address, Val>,
    ) -> u32 {
        let signers = Vec::from_iter(&self.env, signers.iter().map(|k| k.signer.clone()));
        let name = String::from_str(&self.env, "rule");
        self.env.as_contract(&self.account, || {
            add_context_rule(
                &self.env,
                &context_type,
                &name,
                valid_until,
                &signers,
                &policies,
            )
            .id
        })
    }

    /// `add_policy` run as the account; returns the policy id.
    pub fn add_policy_setup(&self, rule: u32, policy: &Address, param: Val) -> u32 {
        self.env
            .as_contract(&self.account, || add_policy(&self.env, rule, policy, param))
    }

    pub fn threshold_param(&self, threshold: u32) -> Val {
        SimpleThresholdAccountParams { threshold }.into_val(&self.env)
    }

    pub fn rg_param(&self, recipients: &[Recipient]) -> Val {
        self.rg_params(recipients).into_val(&self.env)
    }

    pub fn rg_params(&self, recipients: &[Recipient]) -> RecipientGuardParams {
        RecipientGuardParams {
            delay_ledgers: DELAY,
            recipients: Vec::from_slice(&self.env, recipients),
        }
    }

    pub fn only(&self, policy: &Address, param: Val) -> Map<Address, Val> {
        Map::from_array(&self.env, [(policy.clone(), param)])
    }

    /// The agent rule as SPEC §2 describes it: `CallContract(token)`, the
    /// agent as only signer, `simple_threshold(1)`, then recipient-guard
    /// appended with `add_policy` (so it runs second, see NOTES §12.8).
    pub fn agent_rule(&self, recipients: &[Recipient]) -> u32 {
        self.agent_rule_with(None, &[&self.agent], recipients)
    }

    pub fn agent_rule_with(
        &self,
        valid_until: Option<u32>,
        signers: &[&Key],
        recipients: &[Recipient],
    ) -> u32 {
        let rule = self.add_rule(
            ContextRuleType::CallContract(self.token.clone()),
            valid_until,
            signers,
            self.only(&self.threshold, self.threshold_param(1)),
        );
        self.add_policy_setup(rule, &self.policy, self.rg_param(recipients));
        rule
    }

    pub fn rule(&self, id: u32) -> ContextRule {
        self.sa.get_context_rule(&id)
    }

    // ----- route 1: exact error codes via try_invoke_contract_check_auth -----

    /// The digest the account verifies for the fixed payload and these rule ids.
    pub fn digest(&self, rule_ids: &[u32]) -> BytesN<32> {
        AuthDigestPreimage {
            account: self.account.clone(),
            signature_payload: BytesN::from_array(&self.env, &PAYLOAD),
            context_rule_ids: Vec::from_slice(&self.env, rule_ids),
        }
        .digest(&self.env)
    }

    /// Each key signs the real digest.
    pub fn check(
        &self,
        rule_ids: &[u32],
        keys: &[&Key],
        contexts: &[Context],
    ) -> Result<(), Error> {
        let digest = self.digest(rule_ids);
        let sigs = keys
            .iter()
            .map(|k| (k.signer.clone(), k.sign(&self.env, &digest)))
            .collect();
        self.check_sigs(rule_ids, sigs, contexts)
    }

    /// Calls `__check_auth` with exactly these (signer, signature) pairs.
    pub fn check_sigs(
        &self,
        rule_ids: &[u32],
        sigs: std::vec::Vec<(Signer, Bytes)>,
        contexts: &[Context],
    ) -> Result<(), Error> {
        let mut signers = Map::new(&self.env);
        for (signer, sig) in sigs {
            signers.set(signer, sig);
        }
        let payload = AuthPayload {
            signers,
            context_rule_ids: Vec::from_slice(&self.env, rule_ids),
        };
        match self.env.try_invoke_contract_check_auth::<Error>(
            &self.account,
            &BytesN::from_array(&self.env, &PAYLOAD),
            payload.into_val(&self.env),
            &Vec::from_slice(&self.env, contexts),
        ) {
            Ok(()) => Ok(()),
            Err(Ok(e)) => Err(e),
            Err(Err(e)) => panic!("check_auth invoke error: {e:?}"),
        }
    }

    /// `transfer(account, to, amount)` on the rule's token.
    pub fn transfer(&self, to: impl IntoVal<Env, Val>, amount: i128) -> Context {
        transfer_ctx(&self.env, &self.token, &self.account, to, amount)
    }

    // ----- route 2: end-to-end with a real SorobanAuthorizationEntry -----

    /// Next call: `key` signs `contract.fn_name(args)` for the account under `rule`.
    pub fn authorize(
        &self,
        key: &Key,
        rule: u32,
        contract: &Address,
        fn_name: &str,
        args: Vec<Val>,
    ) {
        self.authorize_by(key, key, rule, contract, fn_name, args);
    }

    /// Like `authorize`, but `signing_key` produces the signature claimed for `signer`.
    pub fn authorize_by(
        &self,
        signer: &Key,
        signing_key: &Key,
        rule: u32,
        contract: &Address,
        fn_name: &str,
        args: Vec<Val>,
    ) {
        let env = &self.env;
        let nonce = self.nonce.get() + 1;
        self.nonce.set(nonce);
        let expiration = env.ledger().sequence() + 100;
        let invocation = contract_fn(env, contract, fn_name, args);
        let preimage = AuthDigestPreimage {
            account: self.account.clone(),
            signature_payload: signature_payload(env, nonce, expiration, &invocation),
            context_rule_ids: vec![env, rule],
        };
        let payload = AuthPayload {
            signers: Map::from_array(
                env,
                [(
                    signer.signer.clone(),
                    signing_key.sign(env, &preimage.digest(env)),
                )],
            ),
            context_rule_ids: vec![env, rule],
        };
        env.set_auths(&[auth_entry(
            &self.account,
            nonce,
            expiration,
            to_scval(env, payload),
            invocation,
        )]);
    }

    /// Arguments of `add_recipient` / `remove_recipient` for this account.
    pub fn mgmt_args(&self, rule: u32, recipient: &Recipient) -> Vec<Val> {
        let env = &self.env;
        vec![
            env,
            self.account.into_val(env),
            rule.into_val(env),
            recipient.into_val(env),
        ]
    }

    /// The owner adds `recipient` end-to-end through the `ADMIN` rule.
    pub fn owner_add(&self, rule: u32, recipient: &Recipient) {
        self.authorize(
            &self.owner,
            self.admin,
            &self.policy,
            "add_recipient",
            self.mgmt_args(rule, recipient),
        );
        self.rg.add_recipient(&self.account, &rule, recipient);
    }

    /// The owner removes `recipient` end-to-end through the `ADMIN` rule.
    pub fn owner_remove(&self, rule: u32, recipient: &Recipient) {
        self.authorize(
            &self.owner,
            self.admin,
            &self.policy,
            "remove_recipient",
            self.mgmt_args(rule, recipient),
        );
        self.rg.remove_recipient(&self.account, &rule, recipient);
    }

    /// The owner signs `account.fn_name(args)` end-to-end through `ADMIN`; the caller then makes the call.
    pub fn owner_on_account(&self, fn_name: &str, args: Vec<Val>) {
        self.authorize(&self.owner, self.admin, &self.account, fn_name, args);
    }

    /// The account-wide policy id of recipient-guard on `rule`.
    pub fn rg_policy_id(&self, rule: u32) -> u32 {
        let r = self.rule(rule);
        r.policy_ids
            .get_unchecked(r.policies.first_index_of(&self.policy).unwrap())
    }

    /// The agent pays `to` end-to-end under `rule`. On failure: the error the
    /// caller sees (for a rejected `__check_auth` always `auth_failed()`).
    pub fn pay(&self, rule: u32, to: impl Into<MuxedAddress>, amount: i128) -> Result<(), Error> {
        let to: MuxedAddress = to.into();
        let env = &self.env;
        let args = vec![
            env,
            self.account.into_val(env),
            to.into_val(env),
            amount.into_val(env),
        ];
        self.authorize(&self.agent, rule, &self.token, "transfer", args);
        match self.tok.try_transfer(&self.account, &to, &amount) {
            Ok(_) => Ok(()),
            Err(Ok(e)) => Err(e),
            Err(Err(e)) => panic!("transfer invoke error: {e:?}"),
        }
    }
}

// ---------- OZ helpers (adapted, see header) ----------

fn to_scval<T: IntoVal<Env, Val>>(e: &Env, value: T) -> ScVal {
    ScVal::try_from_val(e, &value.into_val(e)).unwrap()
}

fn contract_fn(
    e: &Env,
    contract: &Address,
    name: &str,
    args: Vec<Val>,
) -> SorobanAuthorizedInvocation {
    let args: std::vec::Vec<ScVal> = args.iter().map(|v| to_scval(e, v)).collect();
    SorobanAuthorizedInvocation {
        function: SorobanAuthorizedFunction::ContractFn(InvokeContractArgs {
            contract_address: contract.into(),
            function_name: name.try_into().unwrap(),
            args: args.try_into().unwrap(),
        }),
        sub_invocations: VecM::default(),
    }
}

fn signature_payload(
    e: &Env,
    nonce: i64,
    expiration: u32,
    invocation: &SorobanAuthorizedInvocation,
) -> BytesN<32> {
    let preimage = HashIdPreimage::SorobanAuthorization(HashIdPreimageSorobanAuthorization {
        network_id: XdrHash(e.ledger().network_id().to_array()),
        nonce,
        signature_expiration_ledger: expiration,
        invocation: invocation.clone(),
    });
    let xdr = preimage.to_xdr(Limits::none()).unwrap();
    e.crypto().sha256(&Bytes::from_slice(e, &xdr)).to_bytes()
}

fn auth_entry(
    address: &Address,
    nonce: i64,
    expiration: u32,
    signature: ScVal,
    root_invocation: SorobanAuthorizedInvocation,
) -> SorobanAuthorizationEntry {
    SorobanAuthorizationEntry {
        credentials: SorobanCredentials::Address(SorobanAddressCredentials {
            address: address.into(),
            nonce,
            signature_expiration_ledger: expiration,
            signature,
        }),
        root_invocation,
    }
}

/// Contract error code as `soroban_sdk::Error`.
pub fn code(n: u32) -> Error {
    Error::from_contract_error(n)
}

/// What a wrong ed25519 signature gives: the host's `ed25519_verify` traps.
pub fn bad_signature() -> Error {
    Error::from_type_and_code(
        soroban_sdk::xdr::ScErrorType::Crypto,
        soroban_sdk::xdr::ScErrorCode::InvalidInput,
    )
}

/// What a caller sees when `__check_auth` rejects a `require_auth` in an
/// end-to-end `try_` call: the host narrows it to one generic error; the real
/// code is only in the diagnostic log (NOTES §12.5, §12.8).
pub fn auth_failed() -> Error {
    Error::from_type_and_code(
        soroban_sdk::xdr::ScErrorType::Context,
        soroban_sdk::xdr::ScErrorCode::InvalidAction,
    )
}

/// The `Error` of a failed `try_` call; panics if the call succeeded.
pub fn err_of<T: core::fmt::Debug, E: core::fmt::Debug>(res: Result<T, Result<Error, E>>) -> Error {
    match res {
        Err(Ok(e)) => e,
        other => panic!("expected an Error, got {other:?}"),
    }
}
