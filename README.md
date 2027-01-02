<p align="center">
  <img src="src/icon.png" width="112" height="112" alt="AKeenetic">
</p>
<h1 align="center">AKeenetic</h1>
<p align="center">Manage AmneziaWG and choose which traffic uses your Keenetic router’s VPN from your Mac.</p>
<p align="center"><strong>English</strong> · <a href="README.ru.md">Русский</a></p>
<p align="center">
  <img alt="Version v0.6" src="https://img.shields.io/badge/version-v0.6-2563eb">
  <img alt="macOS 11+" src="https://img.shields.io/badge/macOS-11%2B-222222?logo=apple">
  <img alt="Apple Silicon and Intel" src="https://img.shields.io/badge/Apple_Silicon_%2B_Intel-334155">
  <img alt="Rust 2024" src="https://img.shields.io/badge/Rust-2024-b45309?logo=rust">
  <img alt="Tauri 2" src="https://img.shields.io/badge/Tauri-2-00758f?logo=tauri">
  <a href="LICENSE"><img alt="MIT" src="https://img.shields.io/badge/license-MIT-15803d"></a>
</p>

AKeenetic connects directly to a Keenetic router you administer. Use it to switch VPN servers without recreating the connection, route selected sites through the VPN, and check your own rules.

![Overview with a selected VPN, handshake, traffic and shortcuts](docs/images/overview.png)

## Features

| Section | What you can do |
| --- | --- |
| **Overview** | Check the last handshake, traffic counters, routes and domains for the selected connection. |
| **Routing** | Search groups by name or domain, compare the proposed changes and review deletions before updating. |
| **My Rules** | Add domains, IP addresses, subnets, service presets or company networks. Check a rule against the router and restore missing settings. |
| **Switch Server** | Import a single-peer `.conf` profile or `vpn://` key. Review server changes while keeping existing routes, domain lists and DNS settings. |

<details>
<summary>Routing · Choose groups</summary>

![Choosing which service groups use the VPN](docs/images/routing.png)
</details>
<details>
<summary>My Rules · Check individual entries</summary>

![Rules for a service, domain and subnet](docs/images/rules.png)
</details>
<details>
<summary>Switch Server · Import a profile</summary>

![Loading an AmneziaWG profile](docs/images/server.png)
</details>

Screenshots use simulated data.

## Install and connect

1. On macOS 11 or later, [build the app from source](CONTRIBUTING.md#build). Open `AKeenetic.app` and allow local network access when macOS asks. Local builds use an ad hoc signature and are not notarized.
2. Enable **WireGuard VPN** on the router and configure a connection. For AmneziaWG profiles with S3, S4 or I1–I5, use KeeneticOS 5.2 or later and import the same file as a temporary connection first.
3. Sign in with the router administrator account. Prefer **HTTPS** with a trusted certificate matching the router hostname. A bare address uses HTTP. **HTTP exposes router configuration and VPN keys to network observers.** The app does not downgrade HTTPS or follow redirects.
4. Choose your VPN in **Overview**. Use **RU / EN** at sign-in or in the sidebar to change languages without signing out. The first launch follows the system language for Russian and defaults to English otherwise. The app remembers your choice.

Click **Refresh Interface** at the bottom of the sidebar, press **⌘R** or click the refresh icon next to the router model to reload router data and refresh the current section. You stay signed in and keep your drafts. Preview any pending changes again before applying them.

## Before changing routes

Export a known good configuration first. Open **Routing → Configure Groups**, review the selection and choose **Preview Changes**. Check the deletions before choosing **Update**. Manual entries outside the selection can be removed. Adding or removing an entry in **My Rules** changes the router immediately.

If iplist returns a mixture of valid and invalid domains, review the skipped entries. Continuing requires confirmation and preserves existing domain lists for that update. IPv4 routes still follow the preview. Empty feeds, no valid domains or an invalid subnet stop the update. Removing at least half of the routes or domains requires separate confirmation.

## Local services

The offline [service catalogue](services.yaml) includes two rules, **ChatGPT and Codex** and **T3 Code and T3 Connect**. Your custom services stay on this Mac in a separate YAML file (up to 512 KiB).

The T3 rule covers five domains and 20 individual IPv4 addresses for the [global Cloudflare Tunnel endpoints](https://developers.cloudflare.com/tunnel/configuration/). Other tunnels using those addresses also go through the VPN. [T3 Connect](https://t3.codes/docs/t3-connect-troubleshooting) needs outbound TCP and UDP access on port 7844.

Go to **My Rules → Add Rule → Services**. **Create** opens the local YAML editor with a sample entry. Replace the example addresses and choose **Validate and Save**. This updates only the catalogue on this Mac. Review the addresses, select the VPN and choose **Add** to apply a rule. The saved rule keeps its original addresses even if the catalogue changes later.

```yaml
services:
  - id: my-service
    name: { en: My service, ru: Мой сервис }
    domains:
      - example.org
    subnets:
      - 192.0.2.0/24
```

- Use a unique `id` of 1–64 ASCII letters, digits, hyphens or underscores. A local entry with the same ID replaces the entire built-in entry. Use plain text or an `en` and `ru` pair for `name` and optional `description`. Include at least one domain, IPv4 address or canonical IPv4 subnet. The default route is not accepted.
- **Open YAML** edits `~/Library/Application Support/AKeenetic/services.local.yaml`. While the **Services** list is visible, the app checks this file every two seconds. Choose **Reload file** to see changes immediately. Editing or removing a service in YAML leaves router settings unchanged. Set `services: []` to clear local entries. Invalid edits are rejected before saving.


## Privacy and backups

- **Backups** opens `~/Library/Application Support/AKeenetic/backups/`. Backups and exported profiles contain plain-text secrets. Never attach them to issues.
- Custom rules in `my.json` are associated with interface names. Different routers can use identical names. Check the target before applying changes. Binding the shared `akeenetic-my` list affects every domain in it. The app blocks conflicting changes.
- **Touch ID** is optional. Select **Save password for Touch ID** at sign-in. AKeenetic requests biometrics before storing or reading a password in the login keychain. The item itself has no biometric access control. Signing out keeps the entry. Use **Remove saved password** to delete it.
- Group requests go to [iplist](https://iplist.opencck.org/). Company searches send names and ASN lookups to [RIPEstat](https://stat.ripe.net/).

## FAQ

**Why does a site fail to load even though the VPN is connected?**  
A recent handshake confirms contact with a peer. Check the rule in **My Rules** and make sure the device uses the router’s DNS. Private DNS or browser DNS may bypass domain routing.

**Does stopping an update undo it?**  
No. Commands already executed may still be active. A later save can persist them. Check the current configuration before continuing.

**Can I still use a password?**  
Yes. If Touch ID is unavailable or cancelled, sign in with your router password.

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md) for building, testing and translation guidelines.

[MIT](LICENSE) · Independent project.
