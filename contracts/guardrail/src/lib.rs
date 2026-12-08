#![no_std]
use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, token, Address, Env, Map, Symbol, Vec,
};

/// Guardrail: On-chain policy engine for autonomous agents on Stellar/Soroban.
///
/// The agent proposes transactions. The contract enforces deterministic policies
/// (per-tx cap, daily volume, allowlists, guardian pause, timelock on policy changes).
/// This moves safety boundaries from prompts into code.

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Owner,
    Guardian,
    Agent,
    Paused,
    Token,
    PerTxCap,
    DailyCap,
    DailySpent,
    DayStart,
    AllowedTargets,   // Map<Address, bool>
    AllowedSelectors, // Map<Symbol, bool>  (function names)
    PendingPolicy,    // for timelock
    PolicyReadyAt,    // ledger timestamp when pending becomes active
    TimelockSeconds,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyUpdate {
    pub per_tx_cap: Option<i128>,
    pub daily_cap: Option<i128>,
    pub allowed_targets: Option<Map<Address, bool>>,
    pub allowed_selectors: Option<Map<Symbol, bool>>,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    NotOwner = 1,
    NotGuardian = 2,
    Paused = 3,
    ExceedsPerTxCap = 4,
    ExceedsDailyCap = 5,
    TargetNotAllowed = 6,
    SelectorNotAllowed = 7,
    InsufficientBalance = 8,
    PolicyNotReady = 9,
    NoPendingPolicy = 10,
    AlreadyInitialized = 11,
    InvalidAmount = 12,
    NotAgent = 13,
}

#[contract]
pub struct Guardrail;

#[contractimpl]
impl Guardrail {
    /// Initialize the vault. Owner can later set policy; guardian can pause.
    pub fn initialize(
        env: Env,
        owner: Address,
        guardian: Address,
        agent: Address,
        token: Address,
        per_tx_cap: i128,
        daily_cap: i128,
        timelock_seconds: u64,
    ) {
        if env.storage().instance().has(&DataKey::Owner) {
            panic_with_error!(&env, Error::AlreadyInitialized);
        }
        owner.require_auth();

        if per_tx_cap <= 0 || daily_cap <= 0 {
            panic_with_error!(&env, Error::InvalidAmount);
        }

        env.storage().instance().set(&DataKey::Owner, &owner);
        env.storage().instance().set(&DataKey::Guardian, &guardian);
        env.storage().instance().set(&DataKey::Agent, &agent);
        env.storage().instance().set(&DataKey::Token, &token);
        env.storage().instance().set(&DataKey::PerTxCap, &per_tx_cap);
        env.storage().instance().set(&DataKey::DailyCap, &daily_cap);
        env.storage().instance().set(&DataKey::DailySpent, &0i128);
        env.storage()
            .instance()
            .set(&DataKey::DayStart, &env.ledger().timestamp());
        env.storage().instance().set(&DataKey::Paused, &false);
        env.storage()
            .instance()
            .set(&DataKey::TimelockSeconds, &timelock_seconds);
        env.storage()
            .instance()
            .set(&DataKey::AllowedTargets, &Map::<Address, bool>::new(&env));
        env.storage().instance().set(
            &DataKey::AllowedSelectors,
            &Map::<Symbol, bool>::new(&env),
        );

        env.storage().instance().extend_ttl(100, 100);
    }

    /// Core spend path used by the agent.
    /// Checks: not paused, per-tx cap, daily cap, target allowlist (if non-empty).
    pub fn spend(env: Env, agent: Address, recipient: Address, amount: i128) {
        agent.require_auth();
        let registered: Address = env.storage().instance().get(&DataKey::Agent).unwrap();
        if agent != registered {
            panic_with_error!(&env, Error::NotAgent);
        }

        if amount <= 0 {
            panic_with_error!(&env, Error::InvalidAmount);
        }

        Self::assert_not_paused(&env);
        Self::assert_within_caps(&env, amount);
        Self::assert_target_allowed(&env, &recipient);

        let token_addr: Address = env.storage().instance().get(&DataKey::Token).unwrap();
        let token_client = token::Client::new(&env, &token_addr);

        // Transfer from this contract to recipient
        token_client.transfer(&env.current_contract_address(), &recipient, &amount);

        // Update daily spent
        let spent: i128 = env.storage().instance().get(&DataKey::DailySpent).unwrap();
        env.storage()
            .instance()
            .set(&DataKey::DailySpent, &(spent + amount));

        // Emit event
        env.events().publish(
            (Symbol::new(&env, "spend"), agent, recipient),
            amount,
        );
    }

    /// Deposit funds into the vault (anyone can top up).
    pub fn deposit(env: Env, from: Address, amount: i128) {
        from.require_auth();
        if amount <= 0 {
            panic_with_error!(&env, Error::InvalidAmount);
        }

        let token_addr: Address = env.storage().instance().get(&DataKey::Token).unwrap();
        let token_client = token::Client::new(&env, &token_addr);
        token_client.transfer(&from, &env.current_contract_address(), &amount);

        env.events()
            .publish((Symbol::new(&env, "deposit"), from), amount);
    }

    /// Guardian emergency pause / unpause.
    pub fn set_paused(env: Env, guardian: Address, paused: bool) {
        guardian.require_auth();
        let stored: Address = env.storage().instance().get(&DataKey::Guardian).unwrap();
        if guardian != stored {
            panic_with_error!(&env, Error::NotGuardian);
        }
        env.storage().instance().set(&DataKey::Paused, &paused);
        env.events()
            .publish((Symbol::new(&env, "paused"),), paused);
    }

    /// Owner proposes a policy change (subject to timelock).
    pub fn propose_policy(env: Env, owner: Address, update: PolicyUpdate) {
        owner.require_auth();
        Self::assert_owner(&env, &owner);

        let timelock: u64 = env
            .storage()
            .instance()
            .get(&DataKey::TimelockSeconds)
            .unwrap();
        let ready_at = env.ledger().timestamp() + timelock;

        env.storage().instance().set(&DataKey::PendingPolicy, &update);
        env.storage().instance().set(&DataKey::PolicyReadyAt, &ready_at);

        env.events().publish(
            (Symbol::new(&env, "policy_proposed"),),
            ready_at,
        );
    }

    /// Apply a previously proposed policy after the timelock has elapsed.
    pub fn apply_policy(env: Env, caller: Address) {
        caller.require_auth();

        let ready_at: u64 = env
            .storage()
            .instance()
            .get(&DataKey::PolicyReadyAt)
            .unwrap_or(0);
        if ready_at == 0 {
            panic_with_error!(&env, Error::NoPendingPolicy);
        }
        if env.ledger().timestamp() < ready_at {
            panic_with_error!(&env, Error::PolicyNotReady);
        }

        let update: PolicyUpdate = env
            .storage()
            .instance()
            .get(&DataKey::PendingPolicy)
            .unwrap();

        if let Some(cap) = update.per_tx_cap {
            env.storage().instance().set(&DataKey::PerTxCap, &cap);
        }
        if let Some(cap) = update.daily_cap {
            env.storage().instance().set(&DataKey::DailyCap, &cap);
        }
        if let Some(targets) = update.allowed_targets {
            env.storage()
                .instance()
                .set(&DataKey::AllowedTargets, &targets);
        }
        if let Some(selectors) = update.allowed_selectors {
            env.storage()
                .instance()
                .set(&DataKey::AllowedSelectors, &selectors);
        }

        // Clear pending
        env.storage().instance().remove(&DataKey::PendingPolicy);
        env.storage().instance().remove(&DataKey::PolicyReadyAt);

        env.events()
            .publish((Symbol::new(&env, "policy_applied"),), ());
    }

    /// Owner can cancel a pending policy change.
    pub fn cancel_pending_policy(env: Env, owner: Address) {
        owner.require_auth();
        Self::assert_owner(&env, &owner);
        env.storage().instance().remove(&DataKey::PendingPolicy);
        env.storage().instance().remove(&DataKey::PolicyReadyAt);
        env.events()
            .publish((Symbol::new(&env, "policy_cancelled"),), ());
    }

    // -------- View helpers --------

    pub fn get_per_tx_cap(env: Env) -> i128 {
        env.storage().instance().get(&DataKey::PerTxCap).unwrap()
    }

    pub fn get_daily_cap(env: Env) -> i128 {
        env.storage().instance().get(&DataKey::DailyCap).unwrap()
    }

    pub fn get_daily_spent(env: Env) -> i128 {
        Self::maybe_reset_day(&env);
        env.storage().instance().get(&DataKey::DailySpent).unwrap()
    }

    pub fn is_paused(env: Env) -> bool {
        env.storage().instance().get(&DataKey::Paused).unwrap_or(false)
    }

    pub fn get_owner(env: Env) -> Address {
        env.storage().instance().get(&DataKey::Owner).unwrap()
    }

    pub fn get_agent(env: Env) -> Address {
        env.storage().instance().get(&DataKey::Agent).unwrap()
    }

    pub fn get_guardian(env: Env) -> Address {
        env.storage().instance().get(&DataKey::Guardian).unwrap()
    }

    // -------- Internal helpers --------

    fn assert_owner(env: &Env, caller: &Address) {
        let owner: Address = env.storage().instance().get(&DataKey::Owner).unwrap();
        if *caller != owner {
            panic_with_error!(env, Error::NotOwner);
        }
    }

    fn assert_not_paused(env: &Env) {
        let paused: bool = env.storage().instance().get(&DataKey::Paused).unwrap_or(false);
        if paused {
            panic_with_error!(env, Error::Paused);
        }
    }

    fn assert_within_caps(env: &Env, amount: i128) {
        let per_tx: i128 = env.storage().instance().get(&DataKey::PerTxCap).unwrap();
        if amount > per_tx {
            panic_with_error!(env, Error::ExceedsPerTxCap);
        }

        Self::maybe_reset_day(env);
        let spent: i128 = env.storage().instance().get(&DataKey::DailySpent).unwrap();
        let daily: i128 = env.storage().instance().get(&DataKey::DailyCap).unwrap();
        if spent + amount > daily {
            panic_with_error!(env, Error::ExceedsDailyCap);
        }
    }

    fn assert_target_allowed(env: &Env, target: &Address) {
        let allowed: Map<Address, bool> = env
            .storage()
            .instance()
            .get(&DataKey::AllowedTargets)
            .unwrap();
        // Empty map = allow all (for early testing). Non-empty = strict allowlist.
        if allowed.len() > 0 {
            let ok = allowed.get(target.clone()).unwrap_or(false);
            if !ok {
                panic_with_error!(env, Error::TargetNotAllowed);
            }
        }
    }

    fn maybe_reset_day(env: &Env) {
        let day_start: u64 = env.storage().instance().get(&DataKey::DayStart).unwrap();
        let now = env.ledger().timestamp();
        // 24h window
        if now >= day_start + 86_400 {
            env.storage().instance().set(&DataKey::DailySpent, &0i128);
            env.storage().instance().set(&DataKey::DayStart, &now);
        }
    }
}

// Needed for panic_with_error! in no_std

use soroban_sdk::panic_with_error;

#[cfg(test)]
mod test;
