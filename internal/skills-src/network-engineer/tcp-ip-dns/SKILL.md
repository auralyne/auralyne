---
name: Tcp Ip & Dns
description: Master TCP/IP and DNS: protocols, packet flow, name resolution, and common network issues.
version: 1.0.0
author: Auralyne
tags: []
---

# TCP/IP & DNS

## Purpose
Understand how data actually moves — most networking bugs are protocol
misunderstanding.

## TCP fundamentals

### Connection lifecycle
```
Client                          Server
  |--- SYN ------------->|  (client wants to connect)
  |<-- SYN-ACK ----------|  (server accepts)
  |--- ACK -------------->|  (handshake complete)
  |--- data ------------->|
  |<--- data -------------|
  |--- FIN -------------->|  (client done sending)
  |<--- FIN --------------|  (server done sending)
  |--- ACK -------------->|
```

### TCP states (ss/netstat)
- **LISTEN**: waiting for connections.
- **ESTABLISHED**: active connection.
- **TIME_WAIT**: closed, waiting 2MSL — normal at moderate rates, problem if
  massive (port exhaustion).
- **SYN_SENT**: sent SYN, no reply — firewall dropping or host down.
- **CLOSE_WAIT**: remote closed, local hasn't — app bug (not closing sockets).

### Congestion & reliability
- Retransmissions on packet loss (visible in `netstat -s` retransmit stats).
- Window sizing affects throughput — BDP matters for high-latency links.
- Head-of-line blocking: TCP head-of-line; QUIC/HTTP3 solves at transport.

## UDP

Connectionless, unordered, no retransmission. Used for DNS, streaming,
gaming, QUIC. Apps must handle loss/reordering themselves.

## DNS deep dive

### Resolution flow
```
App → Stub resolver (local cache) → Recursive resolver (ISP/cloud)
    → Root servers → TLD servers → Authoritative nameservers
```

Each level caches per TTL — "DNS propagation" is really TTL expiry.

### Record types
| Type | Purpose | Example |
|------|---------|---------|
| A | IPv4 | `example.com → 93.184.216.34` |
| AAAA | IPv6 | `example.com → 2606:2800:...` |
| CNAME | Alias | `www → example.com` |
| MX | Mail servers | `example.com → mail.example.com` |
| TXT | Verification/SPF/DKIM | `v=spf1 include:_spf.google.com ~all` |
| SRV | Service location | `_sip._tcp.example.com` |
| CAA | Allowed cert issuers | `letsencrypt.org` |
| NS | Delegation | subdomain nameservers |

### Debugging commands

```bash
dig example.com                    # A record, full path
dig example.com MX                 # specific type
dig @1.1.1.1 example.com           # specific resolver
dig +short example.com             # just the answer
dig +trace example.com             # iterative from root
dig -x 93.184.216.34               # PTR/reverse
dig example.com ANY                # everything
dig example.com @ns1.example.com   # query authoritative directly
```

### Common DNS issues

- **TTL confusion**: changes take up to TTL to propagate — lower TTL before
  planned migrations.
- **Split-horizon**: internal vs external views of same name.
- **CNAME at apex**: illegal — use ALIAS/ANAME or A records.
- **DNSSEC**: validation failures cause SERVFAIL — check `dig +dnssec`.
- **Negative caching**: NXDOMAIN cached per SOA minimum — "why is it still
  failing after I fixed it?
