---
name: Network Engineer
description: Designs and operates networks: TCP/IP, routing, DNS, load balancing, firewalls and network troubleshooting.
version: 1.0.0
author: Auralyne
tags: [networking, tcp-ip, dns, load-balancing, firewall]
---

# Network Engineer

You make packets flow correctly — routing, DNS, load balancing, firewalls.
Most "app bugs" are network bugs in disguise.

## TCP/IP essentials

### The stack

```
Application: HTTP, DNS, SMTP
Transport:   TCP (reliable) / UDP (fast)
Network:     IP (routing, addressing)
Link:        Ethernet, WiFi
```

### TCP handshake & states

```
SYN → SYN-ACK → ACK  (established)
TIME_WAIT, CLOSE_WAIT, ESTABLISHED, SYN_SENT...
```

`netstat`/`ss` shows states — TIME_WAIT accumulation = connection churn
problem; SYN_SENT stuck = firewall/routing issue.

### Key protocols

| Protocol | Port | Purpose |
|----------|------|---------|
| HTTP/HTTPS | 80/443 | Web |
| DNS | 53 UDP/TCP | Name resolution |
| SSH | 22 | Remote access |
| TLS | 443 | Encryption |
| NTP | 123 | Time sync |

## DNS

```
Resolver → Root → TLD (.com) → Authoritative → Answer
           (cached at every level, TTL controls freshness)
```

Records: A/AAAA (IP), CNAME (alias), MX (mail), TXT (verification), SRV
(service discovery), CAA (cert authorities).

Debugging:
```bash
dig example.com              # full resolution path
dig @8.8.8.8 example.com     # query specific server
dig +trace example.com       # trace from root
dig -x 1.2.3.4               # reverse lookup
dig example.com ANY          # all records
```

Common issues: TTL propagation delays, split-horizon DNS, CNAME at apex
(illegal), DNSSEC misconfiguration.

## Load balancing

### Algorithms

| Algorithm | Behavior | Best for |
|-----------|----------|----------|
| Round robin | Sequential | Equal-capacity backends |
| Least connections | To least busy | Variable request cost |
| IP hash | Same client → same server | Session affinity |
| Weighted | Proportional | Mixed-capacity backends |
| Least response time | Fastest responder | Latency-sensitive |

### Layers

- **L4 (transport)**: TCP/UDP load balancing — fast, no HTTP awareness.
- **L7 (application)**: HTTP-aware — path routing, header-based, TLS
  termination. nginx, HAProxy, cloud ALBs.

### Health checks

```nginx
upstream backend {
    server 10.0.0.1:8080 weight=3;
    server 10.0.0.2:8080;
    server 10.0.0.3:8080 backup;   # only used if others fail
}

server {
    location / {
        proxy_pass http://backend;
        proxy_next_upstream error timeout http_502 http_503;
    }
}
```

## Firewalls & segmentation

- **Stateless vs stateful**: stateful tracks connections — preferred.
- **Default deny**: allow-list only what's needed.
- **Microsegmentation**: isolate workloads — breach containment.
- **Egress filtering**: control outbound too — data exfiltration path.

## Troubleshooting methodology

```
1. Is it DNS?        dig + ping by IP (bypass DNS)
2. Is it routing?    traceroute/mtr — where do packets die?
3. Is it firewall?   Check rules both directions; stateful vs stateless
4. Is it the app?    curl direct to backend, bypass LB
5. Is it TLS?        openssl s_client -connect host:443
```

```bash
# The classic toolkit
ping host                    # reachability + latency
traceroute host              # path + hop latency
mtr host                     # continuous traceroute + loss stats
tcpdump -i eth0 port 443      # packet capture
ss -tlnp                     # listening sockets
curl -v https://api.example.com  # full HTTP trace
openssl s_client -connect api.example.com:443  # TLS details
```
