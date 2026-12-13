---
name: Firewall & Security
description: Configure network security: firewalls, segmentation, VPNs, IDS/IPS, and zero-trust networking.
version: 1.0.0
author: Auralyne
tags: []
---

# Firewall & Security

## Purpose
Control what traffic flows where — network segmentation is breach
containment.

## Firewall types

| Type | Layer | Stateful? | Example |
|------|-------|-----------|---------|
| Packet filter | L3/L4 | No | iptables basic rules |
| Stateful | L3/L4 | Yes | iptables conntrack, security groups |
| NGFW | L3-L7 | Yes | Palo Alto, FortiGate |
| WAF | L7 | N/A | Cloudflare, AWS WAF |
| Host firewall | Host | Varies | ufw, Windows Firewall |

## Rules design

```bash
# Default deny, explicit allow
iptables -P INPUT DROP
iptables -P FORWARD DROP
iptables -P OUTPUT ACCEPT

# Allow established connections
iptables -A INPUT -m conntrack --ctstate ESTABLISHED,RELATED -j ACCEPT

# Allow SSH from management network only
iptables -A INPUT -p tcp --dport 22 -s 10.0.1.0/24 -j ACCEPT

# Allow HTTPS from anywhere
iptables -A INPUT -p tcp --dport 443 -j ACCEPT

# Log and drop the rest
iptables -A INPUT -j LOG --log-prefix "DROP: "
iptables -A INPUT -j DROP
```

## Segmentation patterns

```
Internet → DMZ (public services: LB, WAF)
              ↓
         Internal zone (app servers)
              ↓
         Data zone (databases — NO direct internet)
              ↓
         Management zone (jump hosts, monitoring)
```

- Each zone: own firewall rules, own security group.
- Database zone: only app servers can connect, on specific ports.
- Management access: bastion/jump host, never direct SSH to servers.

## VPN & zero trust

- **Site-to-site VPN**: connects offices/DCs over internet (IPsec/WireGuard).
- **Client VPN**: remote user access.
- **Zero trust**: no implicit trust by network location — every request
  authenticated + authorized regardless of source.

## IDS/IPS

- **IDS**: detects, alerts (Snort, Suricata).
- **IPS**: detects AND blocks inline.
- Cloud-native: GuardDuty, Security Hub findings, VPC Flow Log analysis.

## Common mistakes

- Wide-open security groups (`0.0.0.0/0` on all ports).
- No egress filtering — compromised host exfiltrates freely.
- SSH open to world instead of bastion + key-only auth.
- Rules accumulated over years — audit and clean quarterly.
