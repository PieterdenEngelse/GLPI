//! Perf: the nginx page (/perf/nginx). Split out of pages/perf.rs on 2026-12-04.
use super::*;

/// The settings this page can change, and the ones it cannot.
///
/// It writes a Nix file and nothing else. nginx's running config is a store
/// path on a read-only mount and nginx has no runtime settings interface, so
/// unlike the MariaDB variables page there is no "apply it now" at any
/// price - the rebuild is the apply, and it is the reader's to run.
///
/// Three groups, and the third is the point. A directive already emitted by
/// one of the recommended* flags cannot be written here: nginx refuses to
/// start on a duplicate, so offering a field for it would hand the reader a
/// control whose only effect is a web server that will not come back.
#[component]
pub(super) fn NginxTuning() -> Element {
    let report = use_resource(|| async move { api::fetch_nginx_tuning().await });
    // The last refusal, which is where the useful text is: which flag owns
    // the directive, or what the value should have looked like.
    let notice = use_signal(|| None::<String>);

    rsx! {
        match &*report.read_unchecked() {
            None | Some(Err(_)) => rsx! {},
            Some(Ok(r)) => {
                let r = r.clone();
                rsx! {
                    Panel {
                        title: "Settings".to_string(),
                        subtitle: if r.writable {
                            "editable - a rebuild applies them".to_string()
                        } else if r.configured {
                            "read-only in this backend".to_string()
                        } else {
                            "no tuning file configured".to_string()
                        },
                        info: "nginx's running config is a Nix store path, mode 444 on a \
                               read-only mount, and nginx has no runtime settings interface - \
                               no equivalent of SET GLOBAL. So nothing here is applied by this \
                               app. What a field does is write one line into a Nix file the \
                               system config imports; nixos-rebuild switch is what makes it \
                               real, and that is deliberately not a button.\n\n\
                               WHY SOME HAVE NO FIELD. A directive the generated config \
                               already contains cannot be added again - nginx refuses to \
                               start on a duplicate, so the field would produce a web server \
                               that does not come back. Those come from recommendedGzipSettings, \
                               recommendedOptimisation and recommendedTlsSettings, and the row \
                               names which. Changing one means turning its flag off and owning \
                               the whole block it generates, which is a bigger decision than a \
                               text field.\n\n\
                               THE OTHERS DIVIDE IN TWO. Five directives are absent from the \
                               generated config - measured, not assumed - so a tuning file may \
                               add them. Three more are present but have a NixOS option that \
                               REPLACES the generated line rather than repeating it.\n\n\
                               VALUES ARE REBUILT, NOT ECHOED. What reaches the file is \
                               assembled from the parts that matched a per-setting shape, so a \
                               value is either one of the forms that setting takes or it is \
                               refused by name."
                            .to_string(),

                        if !r.configured {
                            div { class: "mb-3 alert alert-info text-sm",
                                "No tuning file. Set GLPI_INV_NGINX_TUNING to a path the system \
                                 config imports - and git add it, because /etc/nixos is a git \
                                 repo and a flake cannot see an untracked file."
                            }
                        }
                        if let Some(n) = notice() {
                            div { class: "mb-3 alert alert-warning text-sm", "{n}" }
                        }

                        div { class: "overflow-x-auto",
                            table { class: "table table-xs",
                                thead {
                                    tr {
                                        th { "setting" }
                                        th { "wanted" }
                                        th { "goes to" }
                                    }
                                }
                                tbody {
                                    for t in r.settings.iter() {
                                        tr { key: "{t.name}",
                                            td { class: "font-mono text-xs whitespace-nowrap",
                                                // Per row, because the panel's
                                                // own modal can only describe
                                                // the three groups in general
                                                // and what a reader wants is
                                                // which one THIS setting is in.
                                                div { class: "flex items-center gap-1.5",
                                                    span { "{t.name}" }
                                                    InfoButton {
                                                        title: t.name.clone(),
                                                        body: tuning_body(t),
                                                    }
                                                }
                                            }
                                            td {
                                                if t.group == "generated" {
                                                    span { class: "text-xs text-base-content/50", "set by the flag" }
                                                } else {
                                                    TuningField {
                                                        name: t.name.clone(),
                                                        wanted: t.wanted.clone().unwrap_or_default(),
                                                        accepts: t.accepts.clone(),
                                                        enabled: r.writable,
                                                        notice,
                                                        report,
                                                    }
                                                }
                                            }
                                            td {
                                                class: if t.group == "generated" { "text-xs text-base-content/50" } else { "text-xs text-base-content/70" },
                                                if t.group == "generated" {
                                                    "{t.via}"
                                                } else {
                                                    "services.nginx.{t.via}"
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        if let Some(path) = r.path.as_ref() {
                            p { class: "mt-2 text-xs text-base-content/60",
                                "Written to {path}. Nothing above is in effect until:"
                                code { class: "ml-1", "sudo nixos-rebuild switch" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One figure in a strip, with its explanation attached to it.
///
/// This page's panels are strips of figures rather than tables, and a figure
/// in a strip is exactly the kind of thing a reader guesses at - is it a
/// limit or a reading, is it per worker or in total. So each carries its own
/// modal, the same rule `StatTile` follows for the dashboard tiles. Not
/// `StatTile` itself: these read value-above-label inside a panel that
/// already has a border, where a daisyUI stat cell brings its own.
#[component]
pub(super) fn Figure(
    value: String,
    label: String,
    body: String,
    /// Colour the figure only when it means something is wrong - `StatTile`'s
    /// rule, for the same reason: a red zero trains the reader to ignore the
    /// colour, and then the one that matters does not register.
    #[props(default = false)]
    alarm: bool,
) -> Element {
    // Cloned before the macro rather than inside it: the label is also
    // formatted into the markup below, and the prop would move it.
    let title = label.clone();

    rsx! {
        div {
            div {
                class: if alarm { "text-2xl font-semibold text-error" } else { "text-2xl font-semibold" },
                "{value}"
            }
            // The button sits on the label line, not beside the number: the
            // figure should stay the thing the eye lands on.
            div { class: "flex items-center gap-1.5 text-xs text-base-content/60",
                span { "{label}" }
                InfoButton { title, body }
            }
        }
    }
}

/// What a directive does, past the one line already printed beside it.
///
/// Keyed by name, not by position: the list of directives is the app's to
/// send and its order is not promised. A name with no entry here gets no
/// button rather than an empty one - a modal is a promise of more than the
/// row already says, and an unkept one is worse than none.
pub(super) const NGINX_DIRECTIVES: [(&str, &str); 16] = [
    (
        "worker_processes",
        "auto resolves to one per core at startup, which is why the figure above can differ \
         from what the file asks for. Each worker is single-threaded and event-driven, so \
         one of them handles thousands of connections and more than one per core buys \
         nothing but context switches. It is read at startup only: a reload will not move \
         it.",
    ),
    (
        "worker_connections",
        "The ceiling on simultaneous connections one worker will hold, idle keepalive ones \
         included - which is what keepalive_timeout trades against. Raising it without \
         raising worker_rlimit_nofile swaps a connection limit for \"too many open files\", \
         because every connection is also a descriptor.",
    ),
    (
        "worker_rlimit_nofile",
        "Every connection, every open file and every log handle is one descriptor, so this \
         has to clear worker_connections with room to spare - twice it is the usual rule \
         for something proxying. Left unset, nginx inherits whatever limit the service \
         manager gave it, which is not a number the capacity figures above know about.",
    ),
    (
        "http2",
        "Multiplexing removes head-of-line blocking between a page's assets, so the gain \
         tracks latency: largest over a slow link, near nothing on this host. Every browser \
         requires TLS for it, so turning it on without a certificate changes nothing one \
         will do. Older nginx spelled it listen ... http2, which is why guides disagree.",
    ),
    (
        "open_file_cache",
        "Keeps descriptors and stat results for a time you choose, so a repeat request skips \
         the syscalls rather than looking the file up again. What it costs is staleness: a \
         file replaced inside that window is still served from the old descriptor. On a \
         document root that is a store path nothing is replaced in place, which makes it \
         cheap here.",
    ),
    (
        "gzip_types",
        "text/html is always compressed and is never in this list - naming it is the common \
         mistake. Everything else is opt in by MIME type, so whether a response is \
         compressed depends on the Content-Type nginx gave it, which is the type printed on \
         each timing card above.",
    ),
    (
        "gzip",
        "Spends processor time to buy bandwidth, so it wins wherever the link is slower than \
         the processor - which is every link that leaves this host. It does nothing for \
         images or anything already compressed, and nothing at all for a type gzip_types \
         does not name.",
    ),
    (
        "gzip_comp_level",
        "1 to 9, and the curve flattens early on text: most of the saving is already there \
         at level 1 and the rest is paid per response, every response. gzip_static avoids \
         the trade entirely for files that can be compressed once, ahead of time.",
    ),
    (
        "keepalive_timeout",
        "The idle seconds before nginx closes a connection it could have reused. Long holds \
         a worker connection open for nothing; short pays the setup again. Whether the \
         current value is buying anything is a measurement rather than a guess - it is the \
         requests-per-connection figure, and it needs a stub_status location to exist.",
    ),
    (
        "sendfile",
        "The file goes kernel to socket without passing through nginx's own memory, saving a \
         copy per response. It applies to files on disk only: nothing coming back from \
         php-fpm takes that path, so it has no effect on a GLPI page.",
    ),
    (
        "tcp_nopush",
        "Holds a response back until a full packet's worth is ready, so a sendfile response \
         is not dribbled out in fragments. It needs sendfile on to do anything at all, and \
         it adds nothing to a proxied response.",
    ),
    (
        "client_max_body_size",
        "nginx refuses the request before PHP is started, so PHP's own upload limits are \
         never reached and nothing in GLPI's log accounts for the loss. The agent reports a \
         failure and GLPI records nothing. A machine with a long software list is where this \
         is met first.",
    ),
    (
        "fastcgi_read_timeout",
        "The clock runs between two successive reads from php-fpm, not across the whole \
         request. On a timeout the PHP worker is still working and will finish, so a long \
         import looks failed in the browser and succeeds underneath it. Set it against \
         PHP's own max_execution_time rather than by feel.",
    ),
    (
        "ssl_protocols",
        "1.3 finishes its handshake in one round trip where 1.2 needs two, which is what \
         puts it on a performance page. Offering only 1.3 locks out old clients; 1.0 and \
         1.1 are what there is to remove, and this build does not offer them anyway.",
    ),
    (
        "ssl_session_cache",
        "shared:SSL:10m is ten megabytes shared by every worker - roughly forty thousand \
         sessions, not ten minutes; the lifetime is ssl_session_timeout. Without a shared \
         cache each worker remembers alone, and a client landing on a different worker \
         starts the handshake over.",
    ),
    (
        "server_tokens",
        "off drops the version from the Server header and from nginx's own error pages, \
         leaving \"nginx\". It does not hide that nginx is there. The version this page \
         shows is read from the binary rather than from a header, so turning it off does \
         not blind the page.",
    ),
];

/// What a build flag buys, past the line already beside it.
pub(super) const NGINX_MODULES: [(&str, &str); 4] = [
    (
        "--with-http_stub_status_module",
        "Compiled in here, so the counters already exist and what is missing is only a place \
         to read them: a location containing stub_status, restricted to localhost. Seven \
         numbers is all it offers - no breakdown by vhost, path or status code, because \
         nginx keeps none.",
    ),
    (
        "--with-http_v2_module",
        "Present, so http2 on is a config change rather than a different nginx. Where it is \
         absent the directive is not ignored, it is a startup error - which is the thing \
         worth knowing before editing the settings below.",
    ),
    (
        "--with-http_v3_module",
        "QUIC runs over UDP and carries its own encryption, so a firewall rule for 443/tcp \
         does not cover it and the TLS reasoning on this page does not transfer. Nothing \
         here uses it; it is listed because its presence is what decides whether the option \
         exists at all.",
    ),
    (
        "--with-http_gzip_static_module",
        "Looks for file.gz beside file and sends that instead, so compression is paid once \
         ahead of time rather than per response. It needs the .gz to be there: a document \
         root built without them is served exactly as before, with nothing to say why.",
    ),
];

/// What a timing is, past the line already under it.
///
/// Keyed on the probe's own name, which is also what `NginxBody` matches on
/// to pair the static reading against the PHP one.
pub(super) const NGINX_PROBES: [(&str, &str); 3] = [
    (
        "static file",
        "The URL is chosen when the reading is taken, from a list of assets GLPI ships - the \
         first that answers 200 is the one timed. Five requests, keepalive off, body \
         included; the median is the figure and the best is beside it because the gap \
         between them is scheduling noise rather than anything about nginx.",
    ),
    (
        "through php-fpm",
        "status.php, which is GLPI's lightest endpoint - so this is close to the floor for a \
         PHP response and not a typical page. Take the static reading off it and what is \
         left is the FastCGI round trip plus GLPI's bootstrap. A real page adds its own \
         queries on top of all of it.",
    ),
    (
        "a path that is not there",
        "The 404 is deliberate and is not nginx refusing anything: GLPI's vhost ends in \
         try_files $uri /index.php, so a path that is not a file on disk is answered by PHP. \
         The bytes are a fully rendered error page. One wrong asset reference therefore buys \
         a GLPI bootstrap on every page view that includes it.",
    ),
];

/// Why this setting has the control it has, in its own terms.
///
/// Built from the row rather than written out sixteen times, because what a
/// reader cannot get from the table is which of the three groups THIS
/// setting is in and what that costs - and the group, the route and the
/// accepted shape are all in the row already.
pub(super) fn tuning_body(t: &api::NginxTunable) -> String {
    match t.group.as_str() {
        "generated" => format!(
            "No field, and not because this one is dangerous: {} already emits this \
             directive, nginx refuses to start on a duplicate, and a second line is all a \
             field here could write. Changing it means turning that flag off and owning \
             every directive it generates, which is a decision rather than an edit.",
            t.via
        ),
        "option" => format!(
            "The generated config does set this, but services.nginx.{} REPLACES that line \
             instead of adding a second one, so it is safe to write. Accepts {}. Nothing \
             happens until the rebuild - this app writes the file and stops there.",
            t.via, t.accepts
        ),
        _ => format!(
            "Absent from the generated config - measured, not assumed - so the tuning file \
             may add it outright, through services.nginx.{}. Accepts {}; an empty box \
             removes the line rather than writing an empty value. Nothing happens until the \
             rebuild.",
            t.via, t.accepts
        ),
    }
}

/// The web server's own page.
///
/// Sibling of /perf/php and /perf/history, and the only one of the three with
/// no window: nothing here is sampled over time, because nginx keeps no
/// counters this app can reach. What it has instead is a comparison - what a
/// file costs against what a PHP page costs, through the same server - and
/// the settings that decide what a request pays before PHP sees it.
#[component]
pub fn PerfNginx() -> Element {
    let report = use_resource(|| async move { api::fetch_nginx().await });

    rsx! {
        div { class: "mb-3 flex flex-wrap items-center gap-x-4 gap-y-2",
            Link { to: Route::Perf {}, class: "link link-primary text-sm", "\u{2190} Perf" }
            InfoButton {
                label: "What is this".to_string(),
                title: "The layer in front of PHP, read from outside it".to_string(),
                body: "nginx publishes runtime counters through a stub_status location that \
                       somebody has to add, and when it is absent there is no second source: \
                       the access log is the only other record of a request and on a packaged \
                       install it belongs to nginx's own user rather than to this service. So \
                       this page reads what an ordinary user can read - the running process, \
                       the config file it was started with, and two timings it takes itself. \
                       THE TWO TIMINGS ARE THE POINT. A static file and a PHP endpoint, over \
                       the same server: the first is nginx alone, the second is nginx plus the \
                       FastCGI round trip plus GLPI's bootstrap. Their difference is what PHP \
                       costs, measured from outside PHP, which is the one reading here that \
                       does not depend on GLPI reporting anything about itself. WHY THE STATIC \
                       FILE IS CHOSEN AND NOT FIXED: GLPI's vhost ends in try_files $uri \
                       /index.php, so a missing path is served BY PHP - timing a 404 would \
                       measure a GLPI bootstrap and label it nginx. Several known assets are \
                       tried and the first that answers 200 is the one timed; if none does, \
                       the probe says so rather than reporting the fastest failure."
                    .to_string(),
            }
        }

        match &*report.read_unchecked() {
            None => rsx! {
                div { class: "flex items-center gap-2 text-sm text-base-content/60",
                    span { class: "loading loading-spinner loading-sm" }
                    "Reading nginx\u{2026}"
                }
            },
            Some(Err(e)) => rsx! { FetchError { error: e.clone() } },
            Some(Ok(r)) => rsx! { NginxBody { report: r.clone() } },
        }

        div { class: "mt-4", NginxTuning {} }
    }
}

/// The readings, the settings, and what is missing.
#[component]
pub(super) fn NginxBody(report: api::NginxReport) -> Element {
    // The pair the page exists for, when both were taken: nginx alone against
    // nginx plus everything behind it. By name, because a third probe landed
    // between them and an index would have quietly compared the wrong two.
    let overhead = match (
        report.probe("static file").and_then(|p| p.median_ms),
        report.probe("through php-fpm").and_then(|p| p.median_ms),
    ) {
        (Some(a), Some(b)) if a > 0.0 && b > a => Some((a, b, b - a)),
        _ => None,
    };
    // The third reading, which is a finding rather than a measurement of
    // nginx: what a path nginx cannot serve costs once try_files has handed
    // it to PHP.
    let missing = report
        .probe("a path that is not there")
        .and_then(|p| p.median_ms.map(|ms| (ms, p.bytes.unwrap_or(0))));

    rsx! {
        // Capacity first and across the width: it is the only figure here that
        // says what the server can take rather than what it is doing, and it
        // is the one a reader checks before a load test.
        if let Some(c) = report.capacity.clone() {
            div { class: "mb-4",
                Panel {
                    title: "What it can take".to_string(),
                    subtitle: match c.concurrent_requests {
                        Some(n) => format!("about {n} proxied requests in flight"),
                        None => "connection ceiling unknown".to_string(),
                    },
                    info: "The arithmetic, which is easy to get wrong in one direction: \
                           capacity is worker_processes times worker_connections, and a \
                           PROXIED request uses two of them - one to the client and one to \
                           php-fpm - so the number of GLPI requests in flight is half the \
                           total. Halved here rather than left to the reader, because the \
                           halving is the part everyone forgets. Where the config does not \
                           set a directive, nginx's own default is used and named below: an \
                           unset directive still has a value, and a blank reading would read \
                           as unlimited. somaxconn is the kernel's ceiling on a listen \
                           backlog - a backlog above it is silently clamped, so the two are \
                           worth seeing together."
                        .to_string(),

                    // Each figure carries its own modal rather than leaning
                    // on the panel's: the arithmetic above explains how they
                    // relate, and what a reader still has to guess at is
                    // what any one of them is on its own.
                    div { class: "flex flex-wrap items-baseline gap-x-8 gap-y-2",
                        Figure {
                            value: c.workers.to_string(),
                            label: if c.workers_auto {
                                "workers (auto)".to_string()
                            } else {
                                "worker process(es)".to_string()
                            },
                            body: "Processes nginx forked to serve connections, counted from \
                                   the running process table rather than read from the \
                                   config - so this is what is serving now, not what the \
                                   file asks for. Each one is single-threaded and \
                                   event-driven, which is why a single worker handles \
                                   thousands of connections at once."
                                .to_string(),
                        }
                        Figure {
                            value: match c.connections_per_worker {
                                Some(n) => n.to_string(),
                                None => "?".to_string(),
                            },
                            label: "connections per worker".to_string(),
                            body: "worker_connections: the ceiling on how many connections one \
                                   worker will hold at once, idle keepalive ones included. It \
                                   is per worker and not per server, so the total is this \
                                   times the figure beside it. Where the config does not set \
                                   it, nginx's own default is in force and is named under \
                                   these figures."
                                .to_string(),
                        }
                        Figure {
                            value: match c.concurrent_requests {
                                Some(n) => n.to_string(),
                                None => "?".to_string(),
                            },
                            label: "proxied requests, at most".to_string(),
                            body: "Workers times connections per worker, divided by two. A \
                                   static file needs one connection and would get the whole \
                                   figure; this is the GLPI number, which is the one worth \
                                   having. And it is a ceiling nginx enforces rather than a \
                                   throughput estimate: php-fpm's own worker count is usually \
                                   the smaller limit, and that is on the PHP page."
                                .to_string(),
                        }
                        Figure {
                            value: match c.somaxconn {
                                Some(n) => n.to_string(),
                                None => "?".to_string(),
                            },
                            label: "somaxconn".to_string(),
                            body: "The kernel's ceiling on how many connections may queue on a \
                                   listening socket before nginx accepts them. nginx's own \
                                   backlog is clamped to it silently, so a config asking for \
                                   more is neither an error nor in effect. It decides what \
                                   survives a burst, not what throughput is."
                                .to_string(),
                        }
                    }

                    if !c.defaults_used.is_empty() {
                        {
                            let defaults = c.defaults_used.join(", ");
                            rsx! {
                                p { class: "mt-3 max-w-prose text-xs text-base-content/60",
                                    "From nginx's defaults rather than from the config: "
                                    span { class: "font-mono", "{defaults}" }
                                    ". Worth knowing before changing either - a value nobody \
                                     chose is a different thing from one somebody did."
                                }
                            }
                        }
                    }
                }
            }
        }

        // The counters, when they exist at all. Full width above the rest for
        // the same reason: accepts against handled is the one reading here
        // that nothing else in this app can substitute for.
        if let Some(st) = report.status.clone() {
            div { class: "mb-4", NginxCounters { status: st } }
        }

        // Stacked, each across the full width. The timings are three rows and
        // the settings are sixteen, so side by side meant one short panel
        // beside a tall one and a column of white space under the short one.
        // Full width also lets each panel lay its own content out
        // horizontally, which is where the room actually goes.
        div { class: "space-y-4",
            Panel {
                title: "What a request costs before PHP".to_string(),
                subtitle: "Taken now, five samples each".to_string(),
                info: "Both timed including the body, with connection reuse off, because a \
                       browser arriving at GLPI does not have a pooled connection either. \
                       The static reading is the whole of what nginx costs: accept, resolve a \
                       path, read a file, write it out."
                    .to_string(),
                // Three cards across rather than three table rows: the rows
                // were a narrow column of text with the whole right-hand side
                // of a full-width panel empty beside them, and the three
                // readings are meant to be compared with each other - side by
                // side is how a comparison reads.
                div { class: "grid gap-3 sm:grid-cols-2 lg:grid-cols-3",
                    for p in report.probes.iter() {
                        div {
                            key: "{p.url}",
                            class: "flex flex-col rounded-box border border-base-300 p-3",
                            div { class: "flex flex-wrap items-baseline justify-between gap-x-2",
                                // The name and its modal together, so the
                                // button belongs to this reading rather than
                                // to the row of three.
                                div { class: "flex items-center gap-1.5",
                                    span { class: "font-medium", "{p.what}" }
                                    if let Some(b) = lookup(&NGINX_PROBES, &p.what) {
                                        InfoButton {
                                            title: p.what.clone(),
                                            body: b.to_string(),
                                        }
                                    }
                                }
                                if let Some(code) = p.status {
                                    span {
                                        class: if code == 200 {
                                            "font-mono text-xs text-base-content/50"
                                        } else {
                                            // Not an error - the 404 is
                                            // deliberate - but it is the
                                            // reason that row is slow, so it
                                            // should not read as an aside.
                                            "font-mono text-xs text-warning"
                                        },
                                        "HTTP {code}"
                                    }
                                }
                            }

                            if let Some(e) = p.error.clone() {
                                div { class: "mt-2 text-xs text-error", "{e}" }
                            } else {
                                div { class: "mt-1 font-mono text-2xl",
                                    if let Some(ms) = p.median_ms {
                                        "{ms:.2} ms"
                                    } else {
                                        "no reading"
                                    }
                                }
                                div { class: "text-xs text-base-content/60",
                                    if let Some(ms) = p.best_ms {
                                        "best {ms:.2}"
                                    }
                                    if let Some(n) = p.bytes {
                                        " \u{b7} {n} B"
                                    }
                                    // The type is what decides whether
                                    // gzip_types matched the response, so it
                                    // belongs beside the encoding rather than
                                    // in a column of its own.
                                    match p.encoding.clone() {
                                        Some(enc) => rsx! { " \u{b7} {enc}" },
                                        None => rsx! {
                                            span { class: "text-warning", " \u{b7} not compressed" }
                                        },
                                    }
                                }
                                if let Some(ct) = p.content_type.clone() {
                                    div { class: "font-mono text-xs text-base-content/40", "{ct}" }
                                }
                            }

                            // Pushed to the bottom so the figures line up
                            // across the three cards whatever the detail
                            // wraps to.
                            p { class: "mt-2 grow text-xs text-base-content/60", "{p.detail}" }
                            div { class: "mt-1 truncate font-mono text-xs text-base-content/40",
                                "{p.url}"
                            }
                        }
                    }
                }

                // The two readings-about-the-readings, side by side: both are
                // short prose, and stacked they left the same right-hand gap
                // the table did.
                div { class: "mt-4 grid gap-x-6 gap-y-3 border-t border-base-300 pt-3 lg:grid-cols-2",
                    if let Some((static_ms, php_ms, diff)) = overhead {
                        div {
                            p { class: "max-w-prose text-sm",
                            "nginx answers a file in "
                            span { class: "font-semibold", "{static_ms:.2} ms" }
                            " and a PHP page in "
                            span { class: "font-semibold", "{php_ms:.1} ms" }
                            ", so about "
                            span { class: "font-semibold", "{diff:.1} ms" }
                            " of that request is PHP and GLPI rather than the web server. \
                             The web server is not what to tune while that holds - and it \
                             is the same shape of comparison the DB page makes underneath."
                        }
                    }
                }

                if let Some((ms, bytes)) = missing {
                    div {
                        p { class: "max-w-prose text-sm",
                            span { class: "font-medium", "A path that is not there costs " }
                            span { class: "font-semibold", "{ms:.1} ms" }
                            " and "
                            span { class: "font-semibold", "{bytes} bytes" }
                            ". That is not nginx refusing it: GLPI's vhost ends in \
                             try_files $uri /index.php, so anything that is not a file on \
                             disk is routed to PHP, which renders a full error page. One \
                             mistyped asset reference in a theme or plugin therefore costs \
                             a GLPI bootstrap on every page view that includes it - and it \
                             shows up in nginx's access log as a 404, not as a slow page."
                        }
                    }
                }
                }
            }

            Panel {
                title: "How it is set up".to_string(),
                subtitle: match report.version.clone() {
                    Some(v) => format!("nginx {v}, {} worker(s)", report.workers),
                    None => format!("{} worker(s)", report.workers),
                },
                info: "Ten directives, read as the first word on a line in the config the \
                       master process was started with - not a parse of the whole file. \
                       nginx's grammar has includes, maps and nesting, and a half-parser \
                       would be wrong in ways nobody reading this page could see. A blank \
                       value means the directive does not appear, so nginx uses its own \
                       default."
                    .to_string(),

                if !report.running {
                    div { class: "alert alert-warning text-sm",
                        "No nginx master process is running. Either something else is \
                         serving GLPI, or it is down - and if it were down, nothing on this \
                         page would have answered."
                    }
                } else if !report.config_readable {
                    div { class: "alert alert-info text-sm",
                        "nginx is running but its config is not readable by this service, \
                         so there is nothing to show below. "
                        if let Some(path) = report.config_path.clone() {
                            "It was started with "
                            span { class: "font-mono text-xs", "{path}" }
                            "."
                        } else {
                            "Its command line does not say which file it used."
                        }
                    }
                } else {
                    // Across the width rather than down it: sixteen directives
                    // as table rows is a column of mostly empty space on any
                    // screen wide enough to read this page on, and the
                    // directives are independent of each other - nothing is
                    // being compared down the column, so nothing is lost by
                    // wrapping them.
                    div { class: "grid gap-3 sm:grid-cols-2 xl:grid-cols-3",
                        for st in report.settings.iter() {
                            div {
                                key: "{st.name}",
                                class: "rounded-box border border-base-300 p-3",
                                div { class: "flex flex-wrap items-baseline justify-between gap-x-3",
                                    // The directive's own modal, beside its
                                    // name: the line under the card says
                                    // what it is for in one sentence, and
                                    // what it leaves out is what the value
                                    // trades against.
                                    div { class: "flex items-center gap-1.5",
                                        span { class: "font-mono text-xs", "{st.name}" }
                                        if let Some(b) = lookup(&NGINX_DIRECTIVES, &st.name) {
                                            InfoButton {
                                                title: st.name.clone(),
                                                body: b.to_string(),
                                            }
                                        }
                                    }
                                    span { class: "font-mono text-sm",
                                        if let Some(v) = st.value.clone() {
                                            "{v}"
                                        } else {
                                            span { class: "text-base-content/40", "not set" }
                                        }
                                    }
                                }
                                p { class: "mt-1 text-xs text-base-content/60", "{st.note}" }
                            }
                        }
                    }

                    if let Some(path) = report.config_path.clone() {
                        p { class: "mt-3 font-mono text-xs text-base-content/50", "{path}" }
                    }
                }

                if !report.modules.is_empty() {
                    div { class: "mt-4 border-t border-base-300 pt-3",
                        div { class: "mb-2 text-xs font-medium text-base-content/70",
                            "What this build can do"
                        }
                        ul { class: "grid gap-1 text-xs sm:grid-cols-2",
                            for m in report.modules.iter() {
                                li { key: "{m.flag}", class: "flex gap-2",
                                    span {
                                        class: if m.present {
                                            "font-mono text-success"
                                        } else {
                                            "font-mono text-base-content/40"
                                        },
                                        if m.present { "yes" } else { "no" }
                                    }
                                    span {
                                        span { class: "font-mono", "{m.flag}" }
                                        span { class: "text-base-content/60", " - {m.note}" }
                                    }
                                    if let Some(b) = lookup(&NGINX_MODULES, &m.flag) {
                                        InfoButton { title: m.flag.clone(), body: b.to_string() }
                                    }
                                }
                            }
                        }
                        if let Some(b) = report.binary.clone() {
                            p { class: "mt-2 font-mono text-xs text-base-content/40", "{b}" }
                        }
                    }
                }

                // Last, because it is the thing to DO rather than a reading.
                if report.running && !report.stub_status {
                    div { class: "mt-3 text-xs text-base-content/60",
                        "No stub_status location, so nginx keeps no counters this page can \
                         read - no request rate, no active connections, no accept backlog. \
                         Adding one to the vhost, bound to localhost, is what would turn \
                         this page from two timings into a history like the other two."
                    }
                }
            }
        }
    }
}
/// nginx's own counters, and the two comparisons that matter in them.
///
/// Its own component because it renders only when a stub_status location
/// exists - the minority case, and the page says how to create one when it
/// does not.
#[component]
pub(super) fn NginxCounters(status: api::NginxStatus) -> Element {
    let dropped = status.dropped.unwrap_or(0);
    let thin_keepalive = status.per_connection.is_some_and(|r| r < 1.5);

    rsx! {
        Panel {
            title: "What it has been doing".to_string(),
            subtitle: "Counters since the master started, not a rate now".to_string(),
            info: "stub_status is the only thing nginx counts, and it counts since the \
                   master process started - so a rate taken from it is an average over that \
                   whole period rather than what is happening at this moment. Two \
                   comparisons carry almost all of the value. ACCEPTS AGAINST HANDLED: if \
                   they differ, nginx DROPPED connections, which happens when it runs out \
                   of worker connections or file descriptors, and nothing else on this \
                   install records that it happened. REQUESTS PER CONNECTION: at one, every \
                   request paid its own connection setup and keepalive is buying nothing - \
                   over TLS that is a handshake each time. Reading and Writing are \
                   instantaneous rather than cumulative, and Writing includes time spent \
                   waiting on php-fpm, which is why it rises when PHP is the bottleneck \
                   rather than nginx."
                .to_string(),

            if let Some(e) = status.error.clone() {
                div { class: "alert alert-warning text-sm",
                    "The config has a stub_status location but it could not be read: {e}"
                }
            } else {
                div { class: "flex flex-wrap items-baseline gap-x-8 gap-y-2",
                    Figure {
                        value: match status.active {
                            Some(n) => n.to_string(),
                            None => "?".to_string(),
                        },
                        label: "active connections".to_string(),
                        body: "Connections open at the instant this page read the counter, \
                               idle keepalive ones included. The only figure in this panel \
                               that is a reading of now rather than a total since the master \
                               started - and it is one reading, so a value close to the \
                               ceiling above is worth taking again before acting on it."
                            .to_string(),
                    }
                    Figure {
                        value: dropped.to_string(),
                        alarm: dropped > 0,
                        label: "dropped (accepts \u{2212} handled)".to_string(),
                        body: "Subtracted here, because nginx publishes the two totals and \
                               never the difference. It counts since the master process \
                               started, so a figure above zero may be from a load test last \
                               month rather than from this morning: the uptime is what dates \
                               it, and a restart is what clears it."
                            .to_string(),
                    }
                    Figure {
                        value: match status.per_connection {
                            Some(n) => format!("{n:.1}"),
                            None => "?".to_string(),
                        },
                        label: "requests per connection".to_string(),
                        body: "Requests divided by handled connections. Above one, setup is \
                               being amortised across several requests; at one, each request \
                               opened and closed its own. HTTP/2 raises it on its own, \
                               because a browser multiplexes a whole page over one \
                               connection - so a low figure with http2 on points at the \
                               clients rather than at the setting."
                            .to_string(),
                    }
                    Figure {
                        value: match status.requests {
                            Some(n) => n.to_string(),
                            None => "?".to_string(),
                        },
                        label: "requests served".to_string(),
                        body: "Every request since the master process started, static and \
                               proxied counted together, with no split by vhost, path or \
                               status code - stub_status keeps one total and nothing else. \
                               Over the uptime it gives an average rate, which is not the \
                               rate now."
                            .to_string(),
                    }
                }

                // items-center here, which the plain row did not need: these
                // three now carry buttons taller than their own text.
                div { class: "mt-3 flex flex-wrap items-center gap-x-6 gap-y-1 text-xs text-base-content/60",
                    if let Some(n) = status.reading {
                        div { class: "flex items-center gap-1.5",
                            span { "reading {n}" }
                            InfoButton {
                                title: "reading".to_string(),
                                body: "Connections nginx is reading a request from right now - \
                                       the header, or the body of an upload. A figure that \
                                       stays high points at slow clients or large submissions \
                                       rather than at anything nginx is doing."
                                    .to_string(),
                            }
                        }
                    }
                    if let Some(n) = status.writing {
                        div { class: "flex items-center gap-1.5",
                            span { "writing {n}" }
                            InfoButton {
                                title: "writing".to_string(),
                                // "in flight", not the obvious word for it:
                                // output.css is generated by scanning these
                                // files for anything class-shaped, and that
                                // word pulled daisyUI's whole component of
                                // the same name into the stylesheet - 1.7 KB
                                // of rules this app never uses.
                                body: "Connections nginx is writing a response to. A proxied \
                                       request counts here for the whole time php-fpm is \
                                       thinking and not only while bytes move, so this is \
                                       nearer to a count of requests in flight than to \
                                       anything about the network."
                                    .to_string(),
                            }
                        }
                    }
                    if let Some(n) = status.waiting {
                        div { class: "flex items-center gap-1.5",
                            span { "waiting {n}" }
                            InfoButton {
                                title: "waiting".to_string(),
                                body: "Idle keepalive connections, held open for a request that \
                                       may never arrive. Each costs one worker connection and \
                                       nothing else, so a large number beside a healthy \
                                       ceiling above is keepalive working rather than a \
                                       problem."
                                    .to_string(),
                            }
                        }
                    }
                    span { class: "font-mono text-base-content/40", "{status.url}" }
                }

                if dropped > 0 {
                    p { class: "mt-3 max-w-prose text-sm text-error",
                        "nginx dropped {dropped} connection(s). That is a connection or \
                         file-descriptor limit rather than a slow page, and the capacity \
                         figures above are where to look first."
                    }
                } else if thin_keepalive {
                    p { class: "mt-3 max-w-prose text-sm",
                        "About one request per connection, so keepalive is buying nothing: \
                         every request is paying its own setup, and over TLS that is a \
                         handshake each time."
                    }
                }
            }
        }
    }
}

/// The body for one of the tables above, or none if nothing was written for
/// that name.
fn lookup(table: &[(&str, &'static str)], name: &str) -> Option<&'static str> {
    table
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, body)| *body)
}
