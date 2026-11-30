        icons.sort((a, b) => a.text.localeCompare(b.text));

        // glpi.nix: CMDB relation groups, inserted ahead of Tabler's own
        // categories. Tabler groups by appearance (Devices, Food, Arrows...);
        // these group by the relation a CI plays, one per GLPI relation table.
        // Same rows as glpi-inv's /inv/icons page - change the two together.
        // An icon may appear in several groups and in its Tabler category too;
        // the stored value is the same `ti-<name>` whichever one it is picked
        // from. Names missing from this GLPI's Tabler set are dropped, not
        // shown as blank entries - except the five aliases below, which are
        // not Tabler icons at all but classes glpi-icon-aliases.css defines.
        const cmdb_aliases = ["vm", "firewall", "rack", "cluster", "ethernet"];
        const cmdb_relations = [
            ["Is located in", ["rack", "building", "building-skyscraper", "map-pin", "cloud", "cloud-computing"]],
            ["Is part of", ["cluster", "stack-2", "stack-3", "layers-intersect", "components"]],
            ["Hosts", ["vm", "server", "server-2", "server-bolt", "device-desktop", "device-laptop", "device-mobile", "printer", "device-tv"]],
            ["Consists of", ["cpu", "cpu-2", "device-sd-card", "disc", "battery"]],
            ["Runs", ["apps", "package", "packages", "terminal-2", "database", "brand-docker", "brand-windows", "brand-ubuntu"]],
            ["Connects to", ["ethernet", "firewall", "network", "router", "switch-horizontal", "wifi", "topology-star", "topology-ring", "sitemap", "plug-connected"]],
            ["Is exposed as", ["world-www", "world", "certificate", "lock", "shield-lock"]],
            ["Is owned / run by", ["users", "user", "user-star"]],
            ["Is bound by", ["briefcase", "license", "file-certificate", "receipt", "file-invoice", "truck", "building-store"]],
            ["Is documented / affected by", ["file-text", "paperclip", "ticket", "tool", "alert-triangle"]],
            ["Depends on / impacts", ["link", "affiliate", "hierarchy", "binary-tree", "arrows-split", "arrows-join", "route", "git-branch"]],
        ];
        icons.unshift(...cmdb_relations.map(([relation, names], i) => ({
            "text": `CMDB ${i + 1} · ${relation}`,
            "children": names
                .filter(name => name in window.tablericons_definitions || cmdb_aliases.includes(name))
                .map(name => ({"id": `ti-${name}`, "text": name})),
        })));
