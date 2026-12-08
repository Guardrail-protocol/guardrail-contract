#![cfg(test)]

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger},
    Address, Env,
};

fn setup() -> (Env, Address, Address, Address, Address) {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(Guardrail, ());
    let owner = Address::generate(&env);
    let guardian = Address::generate(&env);
    let agent = Address::generate(&env);
    let token = env.register_stellar_asset_contract_v2(owner.clone());

    let client = GuardrailClient::new(&env, &contract_id);
    client.initialize(
        &owner,
        &guardian,
        &agent,
        &token.address(),
        &100_0000000i128, // 100 USDC (7 decimals typical)
        &1000_0000000i128,
        &86400u64, // 1 day timelock
    );

    // Mint some tokens to the contract for spending tests
    let token_client = token::StellarAssetClient::new(&env, &token.address());
    token_client.mint(&contract_id, &5000_0000000i128);

    (env, contract_id, owner, guardian, agent)
}

#[test]
fn test_initialize_and_views() {
    let (env, contract_id, owner, guardian, agent) = setup();
    let client = GuardrailClient::new(&env, &contract_id);

    assert_eq!(client.get_owner(), owner);
    assert_eq!(client.get_guardian(), guardian);
    assert_eq!(client.get_agent(), agent);
    assert_eq!(client.get_per_tx_cap(), 100_0000000);
    assert_eq!(client.get_daily_cap(), 1000_0000000);
    assert_eq!(client.is_paused(), false);
    assert_eq!(client.get_daily_spent(), 0);
}

#[test]
fn test_spend_within_cap() {
    let (env, contract_id, _, _, agent) = setup();
    let client = GuardrailClient::new(&env, &contract_id);
    let recipient = Address::generate(&env);

    client.spend(&agent, &recipient, &50_0000000i128);
    assert_eq!(client.get_daily_spent(), 50_0000000);
}

#[test]
#[should_panic(expected = "Error(Contract, #4)")]
fn test_spend_exceeds_per_tx_cap() {
    let (env, contract_id, _, _, agent) = setup();
    let client = GuardrailClient::new(&env, &contract_id);
    let recipient = Address::generate(&env);

    // Cap is 100, try 150
    client.spend(&agent, &recipient, &150_0000000i128);
}

#[test]
fn test_guardian_pause() {
    let (env, contract_id, _, guardian, agent) = setup();
    let client = GuardrailClient::new(&env, &contract_id);
    let recipient = Address::generate(&env);

    client.set_paused(&guardian, &true);
    assert_eq!(client.is_paused(), true);

    // This should panic - we test via should_panic in separate test
    let _ = client.try_spend(&agent, &recipient, &10_0000000i128);
}

#[test]
#[should_panic(expected = "Error(Contract, #3)")]
fn test_spend_while_paused() {
    let (env, contract_id, _, guardian, agent) = setup();
    let client = GuardrailClient::new(&env, &contract_id);
    let recipient = Address::generate(&env);

    client.set_paused(&guardian, &true);
    client.spend(&agent, &recipient, &10_0000000i128);
}

#[test]
fn test_policy_timelock() {
    let (env, contract_id, owner, _, _) = setup();
    let client = GuardrailClient::new(&env, &contract_id);

    let update = PolicyUpdate {
        per_tx_cap: Some(200_0000000i128),
        daily_cap: None,
        allowed_targets: None,
        allowed_selectors: None,
    };

    client.propose_policy(&owner, &update);

    // Too early
    let result = client.try_apply_policy(&owner);
    assert!(result.is_err());

    // Advance time past timelock
    env.ledger().with_mut(|li| {
        li.timestamp = li.timestamp + 86401;
    });

    client.apply_policy(&owner);
    assert_eq!(client.get_per_tx_cap(), 200_0000000);
}

#[test]
#[should_panic(expected = "Error(Contract, #13)")]
fn test_spend_by_non_agent_rejected() {
    let (env, contract_id, _, _, _) = setup();
    let client = GuardrailClient::new(&env, &contract_id);
    let stranger = Address::generate(&env);
    let recipient = Address::generate(&env);

    client.spend(&stranger, &recipient, &10_0000000i128);
}
