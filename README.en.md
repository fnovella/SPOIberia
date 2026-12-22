# SPOIberia (`spoiberia`)

[🇪🇸 Español](README.md) | 🇬🇧 English

Cross-platform **Rust** application with a **triple architecture** (**interactive TUI**, **headless CLI for autonomous agents**, and **native Android app in Jetpack Compose + Rust JNI**) for managing permissions, provisioning document libraries and folders from external matrices, and cloning full **SharePoint Online (Microsoft 365)** sites with transactional persistence and **SQLite Rollback**.

---

## Key Features

### Group & User Permissions + Staging Queue + SQLite Rollback
- **Native OAuth2 Authentication against Microsoft Entra ID**:
  - Supports **Interactive Browser (PKCE)** and **Device Code Flow** with no external binaries required.
  - Automatic multi-resource `refresh_token` exchange for **Microsoft Graph** and **SharePoint Online REST API**.
- **Hybrid SharePoint Site Discovery (Admin / Owner)**:
  - Combines M365 Group owned sites (`/me/ownedObjects`) with SharePoint Search (`contentclass:STS_Site`) and concurrent permission checks (`CurrentUser/IsSiteAdmin` and `EffectiveBasePermissions` bit `ManagePermissions`).
- **Group, Member, `[SCA]` & Site Permission Level Management**:
  - Add/remove users in SharePoint groups and in the virtual **`[SCA]` (*Site Collection Administrators*)** group with M365 directory search, edit **site-level permission levels** for any group (`p` in Tab 1 and `spoiberia groups grant|revoke|set-role` in CLI: *Read*, *Contribute*, *Edit*, *Full Control*, etc.) with SQLite rollback, delete custom groups (`d` / `spoiberia groups delete`), and **export group members** for one, multiple, or all site groups (including `[SCA]`) to CSV/JSON with optional deduplication (`Space` + `e`/`E` in TUI and `spoiberia groups export` in CLI).
- **Staging Queue & Transactional SQLite Persistence (`rusqlite` bundled)**:
  - In the TUI, additions (`[+]` in green) and removals (`[-]` in red) are queued in **Staging** and only executed when you press **`A` (Apply)**.
  - Each applied batch records a **Transaction** in SQLite (`spoiberia.db`) along with the exact `reverse_payload` for each operation, enabling deterministic **LIFO Rollback** of full transactions or individual operations.

### Libraries, Folder Tree, Unique Permissions, Inheritance & External Matrix (CSV / JSON)
- Multi-level **Document Library** and **Folder/Subfolder** tree navigation (`Enter` to drill down, `Backspace`/`u` or `..` to go up), featuring breadcrumb path, depth badge, and live **ancestor inheritance chain** inspection.
- Permission inheritance breaking (`BreakRoleInheritance`) with live upward/downward impact analysis (`CopyParentRoles`, automatic replacement of conflicting inherited roles to prevent permission union, `Limited Access` and `ClearSubscopes` warnings), **unified folder permission management (`p` or `d`)** with a table of current groups, inline access-level switching (`←`/`→`), group addition (`a`) and removal (`d`), **auto-creation of missing SharePoint groups**, and parent inheritance reset with **SQLite LIFO Rollback**.
- **External Matrix Import & Export (`.csv` and `.json`)**:
  - Automatically sorts folders *top-down* by path depth so parent folders are configured before subfolders.

### Full SharePoint Site Cloning
- End-to-end copy from a **Source** site to a **Target** site within the same tenant, with mode selection:
  - **Additive Mode (`--mode additive`, default)**: keeps existing target content and groups, adding/overwriting items from source (including missing *Site Collection Administrators*).
  - **Destructive Mode (`--mode destructive`, with prominent warnings & double confirmation)**: deletes existing non-default libraries, root folders/files in the default library, all existing custom groups in target (before recreating source ones), current group members, and existing *Site Collection Administrators* (protecting system principals, the target site's M365 group, and the executing operator), and purges + replicates **library-level (`SP.List`) unique permissions** before cloning.
  1. Automatic bilingual ES/EN mapping of standard groups (`Owners`/`Propietarios`, `Members`/`Integrantes`/`Miembros`, `Visitors`/`Visitantes`), cloning of missing custom permission levels (`RoleDefinitions`, reversible in SQLite), synchronization of members and *Site Collection Administrators*, and creation of custom groups with their members and site roles.
  2. Creates missing document libraries and performs **Server-Side Copy (`SP.MoveCopyUtil`)** of all folders and files while preserving version history without downloading data locally.
  3. Replicates *top-down* **unique permissions (broken inheritance)** at folder level (and library level `SP.List` in destructive mode) to the equivalent target groups and users, with cross-language resolution of built-in permission levels (*Restricted View*/*Vista restringida*, *View Only*/*Solo ver*, etc.).
  4. **Optional modern Home Page copy (`--include-homepage` / `sites copy-homepage`)**: copies `WelcomePage` (`SitePages/*.aspx`) and `SiteAssets/SitePages/<Page>` images, rewrites site URLs and library GUIDs inside `CanvasContent1`/`LayoutWebpartsContent`/`BannerImageUrl`, publishes the page, and sets the target `WelcomePage` with SQLite rollback (`RestoreWelcomePage`).
  5. **Live visual planning & JSON Clone Plan Export/Import (`clone-plan.json`)**: both planning (`Enter`) and exporting (`e`) in TUI Tab 3 display a live phase-by-phase progress modal with progress bar, operation counters, and recent activity. You can also export the full clone plan to JSON (`--export-plan` / `e`) and re-import it later (`--from-plan` / `i`) with strict `target_site`, path, and GUID validation plus double confirmation if destructive operations are present.
  6. **Live execution log, post-step destination verification, total elapsed time & `.log` export**: automatically verifies each step on the target site and reports total duration (`Total Duration` / `total_duration_ms`) in the TUI modal (via `L`, exportable with `e`), completion summary, CLI output, and `--log-file`.

### SharePoint Offline Sync, OneDrive Shortcuts & Member Sharing Control
- Managed across TUI menus (`o` / `O`) and CLI (`spoiberia sync` / `spoiberia sharing`):
  1. **SharePoint Sync (`sharepoint`)**: toggles `ExcludeFromOfflineClient` via SharePoint Online REST API at both **Site (`SP.Web`)** and **Document Library (`SP.List`)** levels (with recursive subsite support via `--include-subsites`) plus `sync` / `syncCommand` keys in `CustomFormatter`.
  2. **OneDrive Shortcuts (`onedrive`)**: hides or restores only the *"Add shortcut to OneDrive"* keys (`addShortcut`, `addShortcutToOneDriveCommand`) via **JSON View Formatting (`commandBarProps`)** on public library views (`CustomFormatter` on `SP.View`) without affecting the rest of the tenant or blocking file downloads.
  3. **Member Sharing (`MembersCanShare`)**: toggles **Site-level (`SP.Web.MembersCanShare`)** member sharing (with recursive subsite support via `--include-subsites`) to block or allow members from sharing files and folders, restricting sharing to Owners and *Site Collection Administrators* (`spoiberia sharing` / alias `share` in CLI and the site-level `[O]` menu in TUI).
  4. **Block Library Creation & Management (`ManageLists`)**: downgrades `Edit`/`Design` → `Contribute` for `Members` (`AssociatedMember`) and non-Owner custom groups (always protecting `Owners`, `[SCA]`, and `Full Control` groups) across site, unique-permission libraries, and subsites (`spoiberia libraries member-manage status|disable|enable` with optional `--members-only`, and option `[4]` in TUI `[O]` menu).
- Records previous flags and exact `CustomFormatter` backups in SQLite for full **LIFO Rollback**.

### Other: Storage Metrics, User Permissions & Recycle Bin
- **Storage Metrics** (`/_api/site/usage`, recycle bin, and `StorageMetrics` per library/folder): shows site storage usage and quota, recycle bin size, and a size-sorted breakdown (total size including versions, version overhead, file count, `%` of scope, and last modified) with interactive *drill-down* across libraries and subfolders.
- **Check User Permissions** (`getusereffectivepermissions`): inspects effective permissions for any M365/SharePoint user at **site**, **library**, or **folder** level, decodes `BasePermissionsMask`, and reports access sources (*Site Collection Admin*, direct assignment, or SharePoint groups) plus additional user groups without a direct role on that scope. Optionally scans **accessible libraries & folders** (**Mode 1**: root libraries and unique-permission folders; **Mode 2**: propagation to all inherited subfolders) with adaptive depth (default 2 levels on libraries >5,000 items, 3 otherwise, configurable via `--max-depth` / `0` for unlimited) and **CSV/JSON** export (`--include-folders`, `--include-inherited`, `--max-depth`, `--out` in CLI; `f`, `i`, `e` in TUI), plus **send an HTML access-summary email** with direct clickable links to accessible libraries and folders via Microsoft Graph (`me/sendMail`) with automatic fallback to SharePoint `SendEmail` (`--send-email`, `--email-to`, `--email-cc`, `--email-subject`, `--email-method`, `--dry-run` in CLI; `m` in TUI).
- **Recycle Bin** (`/_api/site/RecycleBin` & `/restore()`): browses deleted files and folders (1st and 2nd stage) with stage/type/text filters, multi-selection, and restoration to their original location.
- **Permission Levels (Custom Roles)**: inspects decoded `SP.PermissionKind` bits, creates custom roles (from scratch or copied from an existing level), edits them (`X-HTTP-Method: MERGE`), deletes them with SQLite LIFO rollback, exports/imports JSON definitions, and automatically syncs both missing and divergent custom roles during site cloning.

---

## Interactive Usage (TUI)

Run `spoiberia` without arguments (or `spoiberia tui`):

```bash
spoiberia
```

### TUI Language (`--lang`)
- **Auto-detection (`--lang auto`, default)**: detects the OS language on **Linux** (`LC_ALL`/`LC_MESSAGES`/`LANG`), **Windows** (`GetUserDefaultLocaleName`), and **macOS** (`LC_ALL`/`LANG` or `defaults read -g AppleLanguages`). Spanish locales select **Spanish**; all other locales select **English**.
- **Explicit override via CLI flag or environment variable**:
  ```bash
  spoiberia --lang en
  spoiberia --lang es
  SPOIBERIA_LANG=en spoiberia
  ```

### Main TUI Keyboard Shortcuts
- **Global**: `q` (Quit), `?` (Help), `A` (**Apply Staging queue**), `1`/`2`/`3`/`4`/`5` (Switch site tabs), `O` (Open SharePoint Sync / OneDrive Shortcuts / `MembersCanShare` / Block Members library management `Edit→Contribute` menu for site + all libraries).
- **Site Selector**: `↑`/`↓` (Navigate), `Enter` (Open site), `/` (Local filter), `s` (Search tenant), `u` (Open manual URL), `c` (Set as Clone Source).
- **Tab 1 (Groups & Users)**: `Tab`/`←`/`→` (Switch pane), `Space` (Mark/unmark multiple groups in left pane), `e`/`E` (Export members of marked/selected group(s) `e` or all site groups incl. `[SCA]` `E` to CSV/JSON), `a` (Search M365 user & queue add to group or `[SCA]`), `d` (Left pane: delete custom group with confirmation, protecting `Owners`/`Members`/`Visitors`/`[SCA]`; right pane: remove user from group or `[SCA]`), `g` (Create group), `p` (Edit site permission levels for selected group).
- **Tab 2 (Libraries & Folders)**: `Enter` (Open folder / go up if `..`), `Backspace`/`u` (Go up one level), `o` (Open SharePoint Sync / OneDrive Shortcuts menu for selected library), `O` (Site + all libraries, including `MembersCanShare`), `n` (New folder at current level), `b` (New library), `D` (Delete selected custom library with confirmation; protects default library), `p`/`d` (Manage folder permissions, or root library permissions when focused on Libraries pane: group table, `←`/`→` change access level, `a` add group, `d` remove group), `P` (Advanced inheritance options on folder or root library), `x` (Reset parent / site inheritance), `i` (Import CSV/JSON matrix), `e` (Export CSV/JSON matrix).
- **Tab 3 (Clone Site)**: `Space` (Toggle options, including Additive vs Destructive mode), `s` (Set Source URL), `Enter` (Build Clone Plan with live progress in Staging), `e` (Export full clone plan to `.json` with live progress), `i` (Import validated `.json` plan into Staging), `L` (Open clone execution & verification log; `f` auto-scroll, `e` export `.log`).
- **Tab 4 (Other)**: `↑`/`↓` (Switch between *Storage Metrics*, *Check User Permissions*, *Recycle Bin*, and *Permission Levels (Roles)*), `Enter` (Drill into library/folder, pick user, restore from Recycle Bin, or edit role), `Backspace` (Go up), `u` (Search user), `s` (Cycle scope or stage), `f`/`i`/`e`/`m` (In *Check Permissions*: toggle unique-permission folders `f`, include inherited subfolders `i`, export CSV/JSON `e`, and send access email `m`), `t` (Filter folders/files), `/` (Text filter), `o`/`d` (Sort Recycle Bin by date/name/size/location and direction), `Space` (Mark in Recycle Bin / toggle permission bit in role editor), `n`/`e`/`d`/`x`/`i` (New/Edit/Delete/Export JSON/Import JSON in Roles), `R` (Restore), `r` (Refresh/recheck).
- **Tab 5 (Staging & SQLite History)**: `A` (Apply Staging queue), `R` (**Revert full transaction**), `r` (**Revert single operation**), `d` (Remove item from Staging), `X` (Clear Staging), `L` (Reopen last clone execution log).

---

## Command-Line Mode (CLI for Autonomous Agents & Scripts)

All subcommands support `--json` (or `-o json|table|csv`) and `--dry-run`:

```bash
# 1. Authentication
spoiberia auth status --json
spoiberia auth login [--device-code]

# 2. List or check sites where you are Admin or Owner
spoiberia sites list --json
spoiberia sites check --site "https://contoso.sharepoint.com/sites/MySite" --json
spoiberia sites admins --site "https://contoso.sharepoint.com/sites/MySite" --json
spoiberia sites storage --site "https://contoso.sharepoint.com/sites/MySite" [--library "Documents" --path "01_Exec"] --json
spoiberia sites check-permissions --site "https://contoso.sharepoint.com/sites/MySite" --user "user@contoso.com" [--library "Documents" --path "01_Exec"] [--include-folders] [--include-inherited] [--max-depth 2] [--out perms.csv] [--send-email --dry-run] --json
spoiberia sites recycle-bin --site "https://contoso.sharepoint.com/sites/MySite" [--stage all|1|2 --type all|folder|file --search "text"] --json
spoiberia sites restore-recycle-bin --site "https://contoso.sharepoint.com/sites/MySite" --id "<guid>" --dry-run --json
spoiberia sites copy-homepage --source-site "https://contoso.sharepoint.com/sites/TemplateSite" --target-site "https://contoso.sharepoint.com/sites/NewSite" --dry-run --json

# 3. Groups, members & site-level group roles
spoiberia groups list --site "https://contoso.sharepoint.com/sites/MySite" --json
spoiberia groups members --site "https://contoso.sharepoint.com/sites/MySite" --group "MySite Members" --json
spoiberia groups set-role --site "https://contoso.sharepoint.com/sites/MySite" --group "MySite Members" --role "Contribute" --dry-run --json
spoiberia groups grant --site "https://contoso.sharepoint.com/sites/MySite" --group "SPO_Custom" --role "Read" --dry-run --json
spoiberia groups revoke --site "https://contoso.sharepoint.com/sites/MySite" --group "SPO_Custom" --role "Edit" --dry-run --json
spoiberia groups delete --site "https://contoso.sharepoint.com/sites/MySite" --group "SPO_Custom" --dry-run --json   # Custom groups only; protects Owners/Members/Visitors/SCA
spoiberia groups export --site "https://contoso.sharepoint.com/sites/MySite" --group "MySite Members" --group "[SCA]" --out users.csv --json
spoiberia groups export --site "https://contoso.sharepoint.com/sites/MySite" --all --include-sca --unique --out users.json --json
spoiberia users search --query "novella" --json

# 4. Add or remove users (recording a reversible SQLite transaction)
spoiberia members add \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --group "MySite Members" \
  --users "user1@contoso.com,user2@contoso.com" \
  --note "Requested by agent" \
  --dry-run --json

# 5. SQLite Transaction History & Rollback
spoiberia tx list --json
spoiberia tx show 1 --json
spoiberia tx revert 1 --json

# 6. Libraries (including root library unique permissions), Multi-level Folders, Inheritance & External Matrix (CSV / JSON)
spoiberia libraries permissions \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --library "Documents" \
  --json

spoiberia libraries grant \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --library "Documents" \
  --group "SPO_Exec_Committee" \
  --role "Read" \
  --copy-parent-roles \
  --replace-inherited \
  --dry-run --json

spoiberia libraries revoke \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --library "Documents" \
  --group "MySite Members" \
  --dry-run --json

spoiberia libraries reset-inheritance \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --library "Documents" \
  --dry-run --json

# Prevent Members and non-Owner custom groups (Edit/Design) from creating/managing libraries (downgrades to Contribute on site, unique-permission libraries & subsites; protects Full Control; pass --members-only to touch AssociatedMember only)
spoiberia libraries member-manage status --site "https://contoso.sharepoint.com/sites/MySite" --include-subsites --json
spoiberia libraries member-manage disable --site "https://contoso.sharepoint.com/sites/MySite" --include-subsites --dry-run --json
spoiberia libraries member-manage enable --site "https://contoso.sharepoint.com/sites/MySite" --dry-run --json

spoiberia folders roles \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --json

spoiberia folders permissions \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --library "Documents" \
  --path "01_Exec/Confidential/Sublevel" \
  --json

spoiberia folders grant \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --library "Documents" \
  --path "01_Exec/Confidential" \
  --group "SPO_Exec_Committee" \
  --group "MySite Visitors" \
  --role "Read" \
  --copy-parent-roles \
  --replace-inherited \
  --no-create-group \
  --dry-run --json

spoiberia folders revoke \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --library "Documents" \
  --path "01_Exec/Confidential" \
  --group "MySite Members" \
  --group "SPO_Exec_Committee" \
  --role "Edit" \
  --dry-run --json

spoiberia folders reset-inheritance \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --library "Documents" \
  --path "01_Exec/Confidential" \
  --dry-run --json

spoiberia matrix apply \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --file ./examples/sample-permissions.csv \
  --dry-run --json

spoiberia matrix export \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --library "Documents" \
  --out ./exported-permissions.json

# 7. Full Site Cloning (Additive by default, or Destructive; pass --include-homepage to copy the home page too)
spoiberia clone \
  --source-site "https://contoso.sharepoint.com/sites/TemplateSite" \
  --target-site "https://contoso.sharepoint.com/sites/NewSite" \
  --include-homepage \
  --dry-run --json

# Run clone with destination verification and `.log` audit export
spoiberia clone \
  --source-site "https://contoso.sharepoint.com/sites/TemplateSite" \
  --target-site "https://contoso.sharepoint.com/sites/NewSite" \
  --note "Template clone" \
  --log-file ./clone-audit.log --json

# Destructive mode (deletes existing target content, groups, users, SCAs and unique library permissions; requires --confirm-destructive to execute)
spoiberia clone \
  --source-site "https://contoso.sharepoint.com/sites/TemplateSite" \
  --target-site "https://contoso.sharepoint.com/sites/NewSite" \
  --mode destructive \
  --dry-run --json

# Export and import a full clone plan in JSON (with strict target-site validation & destructive confirmation)
spoiberia clone \
  --source-site "https://contoso.sharepoint.com/sites/TemplateSite" \
  --target-site "https://contoso.sharepoint.com/sites/NewSite" \
  --export-plan ./clone-plan.json --json

spoiberia clone \
  --from-plan ./clone-plan.json \
  --target-site "https://contoso.sharepoint.com/sites/NewSite" \
  --dry-run --json

# 8. SharePoint Offline Sync & OneDrive Shortcuts Control
spoiberia sync status \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --include-subsites --json

# 8a. Suboption: SharePoint offline sync only (`ExcludeFromOfflineClient`)
spoiberia sync sharepoint disable \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --include-subsites \
  --note "Block SharePoint sync" \
  --dry-run --json

# 8b. Suboption: "Add shortcut to OneDrive" button only (`CustomFormatter`)
spoiberia sync onedrive disable \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --library "Documents" \
  --note "Hide OneDrive shortcut" \
  --dry-run --json

# 8c. Both or via `--target sharepoint|onedrive|all`
spoiberia sync disable \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --target all \
  --include-subsites \
  --dry-run --json

spoiberia sync enable \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --library "Documents" \
  --target sharepoint \
  --dry-run --json

# 9. Member Sharing Control (`SP.Web.MembersCanShare`; alias: `share`)
spoiberia sharing status \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --include-subsites --json

spoiberia sharing disable \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --include-subsites \
  --note "Block member sharing" \
  --dry-run --json

spoiberia sharing enable \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --include-subsites \
  --dry-run --json

# 10. Custom Permission Levels Management (`RoleDefinitions`; alias: `role`)
spoiberia roles list --site "https://contoso.sharepoint.com/sites/MySite" --custom-only --json
spoiberia roles show --site "https://contoso.sharepoint.com/sites/MySite" --name "Contribute No Delete" --json

spoiberia roles create \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --name "Contribute No Delete" \
  --copy-from "Contribute" \
  --remove-perm "DeleteListItems,DeleteVersions" \
  --dry-run --json

spoiberia roles update \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --name "Contribute No Delete" \
  --add-perm "ApproveItems" \
  --dry-run --json

spoiberia roles delete \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --name "Contribute No Delete" \
  --dry-run --json

spoiberia roles export \
  --site "https://contoso.sharepoint.com/sites/MySite" \
  --out ./roles-export.json --json

spoiberia roles import \
  --site "https://contoso.sharepoint.com/sites/OtherSite" \
  --file ./roles-export.json \
  --update-existing \
  --dry-run --json
```

---

### Clone Plan JSON Format (`clone-plan.json`)

The exported plan (`--export-plan` in CLI or `e` in TUI) stores the ordered, auditable list of atomic operations (`StagingOp`) to run against the target site. See [`examples/sample-clone-plan.json`](examples/sample-clone-plan.json) for a full example and [`.agents/skills/spoiberia/references/clone-plan-schema.md`](.agents/skills/spoiberia/references/clone-plan-schema.md) for all 28 `op_type` variants.

```json
{
  "version": 1,
  "generated_at": "2026-12-14T12:00:00Z",
  "source_site": "https://contoso.sharepoint.com/sites/TemplateSite",
  "target_site": "https://contoso.sharepoint.com/sites/NewSite",
  "mode": "Additive",
  "note": "Standard site template clone",
  "summary": {
    "total_ops": 2,
    "destructive_ops": 0,
    "groups": 1,
    "roles": 0,
    "libraries": 0,
    "folders_and_files": 1,
    "folder_permissions": 0,
    "settings": 0
  },
  "ops": [
    {
      "op_type": "CreateGroup",
      "params": {
        "site_url": "https://contoso.sharepoint.com/sites/NewSite",
        "group_title": "SPO_Project_Leads",
        "description": "Site project leads"
      }
    },
    {
      "op_type": "ServerSideCopy",
      "params": {
        "source_site_url": "https://contoso.sharepoint.com/sites/TemplateSite",
        "target_site_url": "https://contoso.sharepoint.com/sites/NewSite",
        "source_server_relative_url": "/sites/TemplateSite/Documents/01_Active",
        "target_folder_server_relative_url": "/sites/NewSite/Documents",
        "is_folder": true,
        "overwrite": false
      }
    }
  ]
}
```

- **Top-level fields**: `version` (`1`), `generated_at` (UTC RFC3339), `source_site`, `target_site`, `mode` (`"Additive"` or `"Destructive"`), `note` (optional), `summary` (per-category counters), and `ops` (array of `{ "op_type": "<Variant>", "params": { ... } }`).
- **Security validations on import (`--from-plan` / `i`)**:
  - Enforces `version == 1` and validates all SharePoint URLs (`https://*.sharepoint.com...`, no embedded credentials or custom ports), relative paths (no `..` traversal or NUL bytes), and GUIDs (`library_id`).
  - Requires canonical equality between `plan.target_site`, `--target-site` (or the active TUI site), and the `site_url` of **every operation** in `ops`.
  - Recomputes `summary` directly from `ops` on load: if destructive operations (`DeleteLibrary`, `DeleteFolder`, `DeleteFile`, `DeleteGroup`, `DeleteRoleDefinition`) or `mode == "Destructive"` are present, CLI requires `--confirm-destructive` (unless `--dry-run`) and TUI requires typing `BORRAR`/`DELETE`.

---

## Agent Skill

The repository bundles an agent-ready operational skill at `.agents/skills/spoiberia/SKILL.md` (with CSV/JSON matrix schemas in `.agents/skills/spoiberia/references/matrix-schemas.md` and the clone plan JSON schema in `.agents/skills/spoiberia/references/clone-plan-schema.md`).

To make it globally available outside this repository, symlink or copy `.agents/skills/spoiberia` to `~/.gemini/config/skills/spoiberia`.

---

## Android App (`arm64-v8a`)

Native **Kotlin / Jetpack Compose** app powered by the same Rust core (`libspoiberia.so` via JNI), featuring instant multi-language switching (**Auto**, **Español**, **English**), built-in **Help** on every screen, native system **Back** navigation, and an adaptive red-background SharePoint launcher icon.

- **Included features** (full parity excluding site cloning, which remains desktop/CLI-only):
  - **OAuth2 + PKCE sign-in** via Chrome Custom Tabs (no Device Code).
  - **Sites, Summary & Storage**: search, open by HTTPS URL, storage usage/quota, recycle bin size, and top libraries.
  - **Effective user permissions**: optional library/folder scope, unique or inherited folder scan, **CSV/JSON** export (SAF), and **access email** (ES/EN).
  - **Groups & `[SCA]`**: manage Site Collection Administrators, create/delete custom groups, edit site permission levels, and export members to **CSV/JSON**.
  - **Libraries & Folders**: create libraries/subfolders, delete custom libraries (default library is protected), grant/revoke permissions, break and reset inheritance.
  - **"More" hub**: **Site Policies** (Offline Sync, OneDrive Shortcuts, `MembersCanShare`, `member-manage`), **Recycle Bin** (filters + multi-restore), **Custom Roles** (CRUD + JSON import/export), **Permissions Matrix** (CSV/JSON export/import with preview & queue), **Staging Queue**, and **SQLite Transaction History & LIFO Rollback**.
- **Local build, test & install**:
  ```bash
  ./scripts/build-android.sh debug      # Debug APK (android/app/build/outputs/apk/debug/app-debug.apk)
  ./scripts/build-android.sh release    # R8 release APK (dist/spoiberia-android-arm64.apk)
  gradle -p android testDebugUnitTest   # Unit & Compose UI tests (Robolectric)
  adb install -r android/app/build/outputs/apk/debug/app-debug.apk
  ```
- **Release signing (optional)**: set `ANDROID_KEYSTORE_PATH`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, and `ANDROID_KEY_PASSWORD` (or GitHub Secret `ANDROID_KEYSTORE_BASE64`) to sign with your keystore; otherwise `assembleRelease` falls back to the debug keystore.

---

## Multi-Platform Release Build (Linux, Windows, macOS & Android)

Run the build script to generate standalone artifacts in `./dist/` (pass `SKIP_ANDROID=1` to skip the APK):

```bash
./scripts/build-release.sh
```

Generated artifacts in `dist/`:
- `dist/spoiberia-linux-x86_64` (Linux ELF 64-bit)
- `dist/spoiberia-windows-x86_64.exe` (Windows PE32+ 64-bit)
- `dist/spoiberia-macos-aarch64` (macOS Apple Silicon Mach-O 64-bit)
- `dist/spoiberia-android-arm64.apk` (Android ARM64 R8-minified release APK)
