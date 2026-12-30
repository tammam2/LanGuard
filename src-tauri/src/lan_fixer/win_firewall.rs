use super::win_adapters::init_com;
use windows::core::BSTR;
use windows::Win32::Foundation::VARIANT_BOOL;
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, NetFwPolicy2, NetFwRule, NET_FW_ACTION_ALLOW,
    NET_FW_IP_PROTOCOL_TCP, NET_FW_IP_PROTOCOL_UDP, NET_FW_PROFILE2_ALL, NET_FW_RULE_DIR_IN,
    NET_FW_RULE_DIR_OUT,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

const LAN_TEMP_RULE_NAMES: &[&str] = &[
    "LanGuard-Temp-Ping-In",
    "LanGuard-Temp-Ping-Out",
    "LanGuard-Temp-Discovery-In",
    "LanGuard-Temp-FileDrop-In",
];

fn manage_fw_rule(name: &str, add_spec: Option<(i32, Option<&str>, bool)>) {
    init_com();
    unsafe {
        let Ok(policy): windows::core::Result<INetFwPolicy2> =
            CoCreateInstance(&NetFwPolicy2, None, CLSCTX_ALL)
        else {
            return;
        };
        let Ok(rules) = policy.Rules() else { return };
        let b_name = BSTR::from(name);
        let _ = rules.Remove(&b_name);

        let Some((protocol, local_ports, inbound)) = add_spec else {
            return;
        };

        let Ok(rule): windows::core::Result<INetFwRule> =
            CoCreateInstance(&NetFwRule, None, CLSCTX_ALL)
        else {
            return;
        };
        let _ = rule.SetName(&b_name);
        let _ = rule.SetDescription(&BSTR::from("Managed automatically by LanGuard"));
        let _ = rule.SetProtocol(protocol);
        if let Some(ports) = local_ports {
            let _ = rule.SetLocalPorts(&BSTR::from(ports));
        }
        let _ = rule.SetDirection(if inbound {
            NET_FW_RULE_DIR_IN
        } else {
            NET_FW_RULE_DIR_OUT
        });
        let _ = rule.SetAction(NET_FW_ACTION_ALLOW);
        let _ = rule.SetProfiles(NET_FW_PROFILE2_ALL.0);
        let _ = rule.SetEnabled(VARIANT_BOOL(-1));
        let _ = rules.Add(&rule);
    }
}

pub(super) fn install_lan_firewall_rules() {
    // ICMPv4 (Ping) = protocol 1
    manage_fw_rule("LanGuard-Temp-Ping-In", Some((1, None, true)));
    manage_fw_rule("LanGuard-Temp-Ping-Out", Some((1, None, false)));
    manage_fw_rule(
        "LanGuard-Temp-Discovery-In",
        Some((NET_FW_IP_PROTOCOL_UDP.0, Some("45454-45455"), true)),
    );
    manage_fw_rule(
        "LanGuard-Temp-FileDrop-In",
        Some((NET_FW_IP_PROTOCOL_TCP.0, Some("45457,45458,45460"), true)),
    );
}

pub(super) fn remove_lan_firewall_rules() {
    for name in LAN_TEMP_RULE_NAMES {
        manage_fw_rule(name, None);
    }
}

pub(super) fn set_self_share_rule(enable: bool) {
    let spec = enable.then_some((NET_FW_IP_PROTOCOL_TCP.0, Some("45458"), true));
    manage_fw_rule("LanGuard-SelfShare-In", spec);
}
