---
name: Network Troubleshooting
description: Diagnose network problems systematically: connectivity, latency, DNS, TLS, and packet analysis.
version: 1.0.0
author: Auralyne
tags: []
---

# Network Troubleshooting

## Purpose
Systematically isolate where packets fail — methodical beats guessing.

## The OSI bottom-up method

```
Layer 1-2: Physical/link — cable, NIC, switch port
Layer 3:   IP — addressing, routing, fragmentation
Layer 4:   TCP/UDP — ports, connections, state
Layer 5-7: Session/presentation/application — TLS, HTTP, app logic
```

Test bottom-up: if layer 3 fails, layers above can't work.

## Diagnostic toolkit

### Connectivity & path
```bash
ping -c 4 host                 # reachability + RTT
ping -c 4 -s 1400 host         # MTU/fragmentation issues
traceroute host                # path, per-hop latency
mtr --report host              # loss% per hop over time
```

### Ports & connections
```bash
ss -tlnp                       # listening sockets + processes
ss -tnp state established      # active connections
nc -zv host port               # port reachability
curl -v https://host           # full HTTP exchange
```

### DNS
```bash
dig host +short                # answer only
dig @resolver host             # specific server
dig +trace host                # full resolution path
nslookup host
```

### TLS
```bash
openssl s_client -connect host:443 -servername host
# Shows: cert chain, protocol, cipher, expiry
curl -vI https://host          # cert validation errors visible
```

### Packet capture
```bash
tcpdump -i eth0 -nn host 1.2.3.4 and port 443 -c 100
tcpdump -i eth0 -w capture.pcap  # then analyze in Wireshark
```

## Latency diagnosis

```
ping gateway            → LAN latency (should be <1ms)
ping first-hop-router   → WAN latency
ping target             → end-to-end

High RTT everywhere → congestion/peering issue
High RTT to one hop  → that link is congested
Packet loss anywhere → retransmissions compound latency
```

## Common failure signatures

| Symptom | Likely cause |
|---------|--------------|
| Works by IP, fails by name | DNS resolution |
| Connects then resets | Firewall mid-connection drop, TLS mismatch |
| Intermittent timeouts | Packet loss, MTU issues, overloaded LB |
| Slow but no errors | Latency, DNS lookup delays, TLS handshake |
| 502/504 from LB | Backend down/unreachable/timeout |
| TLS handshake fails | Cert expired, SNI mismatch, protocol version |
