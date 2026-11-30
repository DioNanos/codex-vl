// codex-rs/fork-gate/tests/sanitization_gate.rs
//
// Gate di sanificazione pre-publish per il fork codex-vl.
//
// PERCHE' E' UN TEST E NON UNA CHECKLIST. La verifica prima di pubblicare
// c'e' gia' — il grep anti-leak manuale nella fork feature checklist, area
// "Fork identity and release safety" — ma la si fa a mente, ricostruendo
// l'elenco dei motivi da cercare. Una lista scritta a mano copre cio' che
// ricordi; un test copre cio' che c'e', e fallisce prima del publish invece
// che dopo. Il rationale specchia quello del gate dell'albero pubblicato:
// a list of forbidden reasons, applied to the files that ship.
//
// Ogni voce vietata dice PERCHE' e' vietata: un elenco di stringhe senza
// motivo si svuota di senso e prima o poi qualcuno ne toglie una per far
// passare la suite. Un test ausiliario prova che i motivi MORDANO ancora,
// su testo costruito apposta, e che NON mordano i casi legittimi (falsi
// positivi). Un binario inatteso in un file di testo FA FALLIRE, non e'
// saltato in silenzio.
//
// The gate is RED on the base commit: the three classes exist. It does not repair
// il codice, segnala. Le riparazioni le decide l'operatore.
//
// I needle vietati sono costruiti a FRAMMENTI (mai letterali nel sorgente):
// cosi' il guardiano non si auto-accusa e non porta dentro, per
// definizione, le stesse tracce che cerca.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

// ---- infra ----------------------------------------------------------------

/// Radice del repo: cercata a RUNTIME, non cotta nel binario alla compilazione.
///
/// Il difetto che chiude: la radice era calcolata da `env!("CARGO_MANIFEST_DIR")`
/// — macro di COMPILAZIONE, il cui valore resta dentro il binario di test. Un
/// binario riusato dalla cache dopo che il worktree di build era stato rimosso
/// cercava la radice in un path morto: il gate era verde o rosso a seconda di
/// WHERE it had been built, not what the tree contained (measured: three tests
/// panicavano col path di un worktree cancellato, e solo `cargo clean -p
/// fork-gate` restituiva la verita').
///
/// Le fonti, in ordine, sono tutte RUNTIME:
/// 1. la variabile d'ambiente CARGO_MANIFEST_DIR LETTA A RUNTIME: sotto
///    `cargo test` cargo la imposta per il processo di test a OGNI esecuzione,
///    col path del workspace vivo;
/// 2. la cwd: per l'esecuzione manuale del binario, da qualunque punto del
///    repo si parta.
/// Si risale finche' esiste un `.git` — file nei worktree, directory nel
/// checkout pieno: `.exists()` copre entrambi. Se nessuna fonte porta a una
/// radice il gate NON indovina: fallisce dicendo cosa ha provato, perche' puo'
/// succedere e come rimediare (`msg_radice_non_trovata`).
fn repo_root() -> PathBuf {
    let mut fonti: Vec<PathBuf> = Vec::new();
    if let Ok(m) = std::env::var("CARGO_MANIFEST_DIR") {
        if !m.is_empty() {
            fonti.push(PathBuf::from(m));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        fonti.push(cwd);
    }
    for f in &fonti {
        if let Some(root) = radice_da(f) {
            return root;
        }
    }
    panic!("{}", msg_radice_non_trovata(&fonti));
}

/// Risale da `start` finche' esiste `.git`. Pura: nessuna ipotesi, o la radice
/// con un `.git` VERO o None.
fn radice_da(start: &Path) -> Option<PathBuf> {
    let mut dir = start.to_path_buf();
    loop {
        if dir.join(".git").exists() {
            return Some(dir);
        }
        if !dir.pop() {
            return None;
        }
    }
}

/// Il fallimento PARLANTE: se il gate non sa dove guardare, lo DICE — fonti
/// the sources tried, the most likely cause, and the remedy. An ambiguous panic here
/// si legge come un difetto di sanificazione e innesca la caccia al leak
/// sbagliata; uno che spiega se stesso si risolve in un minuto.
fn msg_radice_non_trovata(fonti: &[PathBuf]) -> String {
    let elenco = fonti
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "radice del repo non trovata (nessun .git risalendo da: {elenco}). \
         Il gate guarda l'albero da cui viene ESEGUITO, non quello in cui e' stato \
         compilato: eseguilo da dentro il repo (o con CARGO_MANIFEST_DIR che punti al \
         workspace vivo). Se il binario proviene dalla cache di build di un worktree \
         rimosso, `cargo clean -p fork-gate` forza la ricompilazione dal repo corrente. \
         Non e' un difetto di sanificazione: il gate non sa dove guardare e lo dichiara, \
         invece di morire in un punto ambiguo."
    )
}

/// `git -C <root> <args>`: panic se fallisce, restituisce stdout (lossy).
fn git(root: &Path, args: &[&str]) -> String {
    match Command::new("git").arg("-C").arg(root).args(args).output() {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
        Ok(o) => panic!(
            "git {:?} fallito (status {}): {}",
            args,
            o.status,
            String::from_utf8_lossy(&o.stderr)
        ),
        Err(e) => panic!("git non eseguibile: {e}"),
    }
}

/// Come `git` ma non panic: ritorna Some(stdout) se ok, None se fallisce. Per
/// comandi opzionali nel fixture (es. `update-ref -d` di un ref che puo' non
/// esserci): non far cadere il test per un ref assente.
fn git_try(root: &Path, args: &[&str]) -> Option<String> {
    match Command::new("git").arg("-C").arg(root).args(args).output() {
        Ok(o) if o.status.success() => Some(String::from_utf8_lossy(&o.stdout).into_owned()),
        _ => None,
    }
}

/// Concatena frammenti in una String: un needle costruito non e' mai un
/// letterale nel sorgente del gate.
fn joined(parts: &[&str]) -> String {
    let mut s = String::new();
    for p in parts {
        s.push_str(p);
    }
    s
}

/// Vero se `haystack` contiene `needle`, case-insensitive (ASCII). Per i
/// trailer git e le firme di generazione: il trailer `co-authored-by`
/// scritto in minuscolo da un tool diverso deve mordere quanto `Co-Authored-By`
/// o `CO-AUTHORED-BY`. NON si usa per l'handle dell'operatore, che resta
/// case-sensitive (vedi `op_handle`): `dag` minuscolo e' un'altra cosa
/// (directed acyclic graph) e intercettarlo sarebbe gridare al lupo.
fn contains_ci(haystack: &str, needle: &str) -> bool {
    haystack
        .to_ascii_lowercase()
        .contains(needle.to_ascii_lowercase().as_str())
}

// ---- autenticazione del remote upstream ------------------------------------

// Repository upstream atteso: il CRITERIO e' scritto qui nel test, non
// assunto dall'ambiente. codex-vl e' un fork DOWNSTREAM di openai/codex su
// GitHub: that is the only reference it makes sense to measure commits against
// "nostri". Si accetta sia HTTPS sia SSH dello STESSO repo: l'identita' e'
// "host/owner/repo", il protocollo e' un dettaglio che non deve far fallire
// un remote legittimo. Ma un remote che punta a un ALTRO repo — un fork
// qualunque, un mirror, un repo sbagliato — NON e' ammesso. Il difetto che
// questo chiude: il gate verificava che l'insieme dei commit "nostri" fosse
// NON VUOTO, non che fosse quello GIUSTO. Se il remote punta altrove,
// l'insieme risulta non vuoto e SBAGLIATO: superata la guardia sul vuoto, il
// the comparison uses the wrong reference, and a commit with
// attribuzione AI resterebbe nascosto (presente nel remote sbagliato =>
// classificato "upstream" => non ispezionato). La stessa forma di ieri —
// "the gate selects something" against "the gate selects what it claims
// di guardare". Ora il gate autentica il remote PRIMA di fidarsene: se non
// e' quello atteso, FALLISCE dicendo perche' — non prova a indovinare e non
// degrada silenziosamente.
const UPSTREAM_HOST: &str = "github.com";
const UPSTREAM_REPO: &str = "openai/codex";

/// Normalizza un URL di remote git alla forma canonica "host/owner/repo"
/// (lowercase, senza suffisso .git). Riconosce SOLO le forme HTTPS
/// (https://host/owner/repo[.git]) e SSH con scheme (ssh://git@host/owner/repo)
/// e scp-like (git@host:owner/repo). Tutto il resto viene RIFIUTATO (None).
///
/// Questo e' un confine di sicurezza, non un normalizzatore tollerante: un
/// parser permissivo qui fabbrica una prova falsa invece di nessuna prova. Il
/// difetto che chiude: un URL locale come
/// `file:///tmp/source@github.com/openai/codex.git` si canonizzava come
/// `github.com/openai/codex` — scheme qualunque accettato e '@' raccolto
/// ovunque (rfind su tutta la stringa, anche nel path) — per cui sia la
/// configurazione sia FETCH_HEAD passavano per il repository atteso e un
/// commit vietato restava nascosto. Regole:
/// - scheme ammessi elencati (https, ssh); ogni altro scheme (file, git, http,
///   ...) e' None;
/// - '@' interpretato solo dove ha significato di userinfo: nell'autorita'
///   (fra "://" e il primo '/'), non nel path; nella forma scp-like, solo se
///   non c'e' un '/' prima del ':' (un '/' prima del ':' significa che il ':'
///   sta nel path, non e' scp-like);
/// - host preso per intero e confrontato per intero dai chiamanti (== / !=):
///   un lookalike come github.com.altro.example non coincide.
/// When in doubt, reject (None) instead of normalizing: a false positive costs a
/// human check, and a false negative lets a trace ship.
fn canonical_remote(url: &str) -> Option<String> {
    let u = url.trim();

    // scheme://... : SOLO https e ssh. L'autorita' e' la porzione fra "://" e
    // il primo dei caratteri '/', '?' o '#' (RFC 3986 §3.2: l'autorita'
    // termina al primo di path / query / fragment). Solo DENTRO l'autorita'
    // cosi' delimitata l' '@' ha significato di userinfo (user@host); un '@'
    // che cade nel path, nella query o nel fragment non e' userinfo.
    //
    // Il difetto che questo chiude: delimitare l'autorita' solo sul '/' faceva
    // considerare authority tutta la porzione fino al primo '/', inclusi eventuali
    // '?' e '#'. Cosi' `https://127.0.0.1:9?@github.com/openai/codex.git` — dove
    // l'autorita' reale e' `127.0.0.1:9` e `@github.com` e' QUERY — veniva
    // canonizzato come `github.com/openai/codex` (l' '@' dopo '?' raccolto come
    // userinfo): il gate si fidava di un remote che Git contatta altrove. Lo
    // stesso con '#' al posto di '?'. Ora l'autorita' termina al primo di '/?#
    // e l' '@' e' cercato solo dentro essa.
    if let Some(idx) = u.find("://") {
        // scheme CASE-SENSITIVE: non e' RFC 3986 (che lo vorrebbe
        // case-insensitive), e' il vero trasporto Git. Misurato (nessuna
        // connessione: fallisce PRIMA di ogni I/O): `git ls-remote
        // 'HTTPS://127.0.0.1:1/x'` -> "git: 'remote-HTTPS' is not a git
        // command" — Git cerca un remote helper esterno chiamato
        // git-remote-<scheme ESATTO, case preservato>, e solo git-remote-
        // https/git-remote-ssh minuscoli sono built-in. Con lo scheme
        // minuscolo verso lo stesso indirizzo, Git TENTA davvero la
        // connessione ("Failed to connect", non "is not a git command"):
        // il case conta per il dispatch, non e' un dettaglio cosmetico.
        // Un canonical_remote che lowercased lo scheme accettava
        // "HTTPS://github.com/..." come repository atteso — un URL che
        // Git stesso rifiuta di usare per QUALSIASI fetch reale, prima di
        // contattare alcunche'.
        let scheme = u.get(..idx)?;
        if scheme != "https" && scheme != "ssh" {
            return None;
        }
        let after = &u[idx + 3..];
        if after.is_empty() {
            return None;
        }
        let auth_end = after
            .find(|c| c == '/' || c == '?' || c == '#')
            .unwrap_or(after.len());
        let (auth, path) = after.split_at(auth_end);
        // https con PIU' di un '@' nell'autorita': Git (curl) tratta il
        // PRIMO '@' come separatore userinfo/host e lascia tutto il resto —
        // ogni '@' aggiuntivo incluso — come stringa host. Quella stringa
        // contiene '@', non e' un hostname valido, e curl rifiuta la
        // richiesta con "Bad hostname" PRIMA di qualunque connessione: non
        // esiste un host DNS-risolvibile diverso da quello atteso che Git
        // contatterebbe davvero in questo caso — solo un fallimento sempre e
        // comunque. Misurato (git credential fill e git ls-remote, nessun
        // sensitive data at stake): "https://a@b@github.com/..." -> Git
        // prova ad accedere a "https://b@github.com/..." e fallisce "URL
        // rejected: Bad hostname" — mai su github.com. Leggere qui l'ULTIMO
        // '@' (rfind) come faceva prima produceva "github.com": un host che
        // il parser dichiarava atteso mentre Git non l'avrebbe MAI
        // contattato. Per ssh:// e scp-like il discorso e' diverso: Git
        // passa la stringa intera a ssh senza parsarla lui stesso, ed e' SSH
        // (verificato con `ssh -G`) a usare l'ULTIMO '@' — li' rfind resta
        // corretto, per questo il controllo qui e' ristretto a https.
        if scheme == "https" && auth.matches('@').count() > 1 {
            return None;
        }
        // host: dopo l'ultimo '@' DENTRO l'autorita', prima di ':' (porta).
        let host = match auth.rfind('@') {
            Some(a) => &auth[a + 1..],
            None => auth,
        };
        let host = host.rsplit_once(':').map(|(h, _)| h).unwrap_or(host);
        if host.is_empty() {
            return None;
        }
        // tail: path SENZA query/fragment. Dopo l'autorita' ci puo' essere una
        // query ('?') o un fragment ('#') prima del path: le si scarta, il
        // canonical e' host/path — un URL con query/fragment che falsifica il
        // path atteso non deve passare per il repo atteso.
        let path = path.split_once('?').map(|(p, _)| p).unwrap_or(path);
        let path = path.split_once('#').map(|(p, _)| p).unwrap_or(path);
        let tail = path.trim_matches('/');
        // il suffisso ".git" va tolto dal PATH CANONICO, dopo aver scartato
        // query e fragment — non dall'URL grezzo intero. Il difetto che
        // questo chiude: lo strip avveniva su `url` prima ancora di
        // delimitare l'autorita' (`url.strip_suffix(".git")`), quindi
        // funzionava SOLO se ".git" era l'ultimo carattere dell'URL intero.
        // Con una query o un fragment in coda — "...codex.git?foo=bar",
        // "...codex.git#readme" — l'URL non finisce piu' per ".git": lo
        // strip non aveva effetto, ".git" restava nel path canonico
        // ("github.com/openai/codex.git" invece di
        // "github.com/openai/codex"), il confronto con l'atteso falliva, e
        // un remote PERFETTAMENTE ONESTO veniva rifiutato con un messaggio
        // that claims "points at another repo" — false, and in the wrong place:
        // il difetto era nel parser, non nel remote.
        let tail = tail.strip_suffix(".git").unwrap_or(tail);
        if tail.is_empty() {
            return None;
        }
        return Some(format!("{host}/{tail}").to_ascii_lowercase());
    }

    // forma scp-like: [user@]host:owner/repo. Qui l' '@' e' userinfo (forma
    // canonica scp) e il ':' separa host da path. Ma la forma e' valida SOLO
    // se non c'e' nessun '/' prima del ':': un '/' prima del ':' significa che
    // il ':' sta nel path (forma locale o altro), non e' scp-like. Senza questo
    // controllo, "tmp/source@github.com:owner/repo" — '@' in un prefisso di
    // path — si canonizzava come l'host atteso: la stessa regola permissiva
    // del ramo scheme, applicata in un altro modo.
    if let Some(c) = u.find(':') {
        let before = &u[..c];
        if !before.contains('/') {
            let host = match before.rfind('@') {
                Some(a) => &before[a + 1..],
                None => before,
            };
            let tail = u[c + 1..].trim_end_matches('/');
            // stesso strip del ramo scheme:// sopra, per coerenza (qui non
            // c'e' query/fragment da scartare prima: SSH non ha quella
            // sintassi, l'intero resto dopo ':' e' path letterale).
            let tail = tail.strip_suffix(".git").unwrap_or(tail);
            if host.is_empty() || tail.is_empty() {
                return None;
            }
            return Some(format!("{host}/{tail}").to_ascii_lowercase());
        }
    }

    None
}

// ---- concordanza col comportamento REALE di Git ----------------------------
//
// La conformita' a RFC 3986 non e' la proprieta' che serve: e' un mezzo. La
// proprieta' che serve e': il parser deve vedere LO STESSO HOST che
// contatterebbe Git. Oggi coincidono per ogni URL provato, ma nessun test le
// bound them — RFC conformance was checked against an interpretation
// written by hand in the test, not against Git itself. The functions below
// chiedono a Git quale autorita' risolverebbe per un URL, SENZA MAI aprire
// una connessione di rete.
//
// https:// e ssh://: `git credential fill` fa il PARSING REALE che il
// trasporto userebbe per il lookup delle credenziali (stessa logica di
// http.c/connect.c) — non una ricostruzione a mano. Il credential.helper va
// SEMPRE azzerato esplicitamente (`-c credential.helper=`) PRIMA di
// aggiungerne uno fittizio: altrimenti si accoda a un helper REALE gia'
// configurato a livello di sistema/globale, che per un host reale (es.
// github.com) puo' restituire una credenziale VERA dell'operatore in chiaro
// on the command's stdout — measured while developing this same
// test. L'helper fittizio risponde SEMPRE con user/pass finti, cosi' `git
// credential fill` non tenta mai I/O interattivo ne' di rete.
//
// scp-like ([user@]host:owner/repo): per SSH, Git passa la stringa
// the "destination" AS-IS to the ssh command, without interpreting it
// itself. That command is intercepted with GIT_SSH_COMMAND — a script that
// stampa il suo primo argomento su STDERR e muore subito, prima di aprire
// un socket — per catturare la destination esatta che Git avrebbe usato,
// poi si chiede a `ssh -G <destination>` come SSH stesso la risolverebbe
// (hostname reale): di nuovo nessuna connessione, `-G` stampa la
// configurazione effettiva e basta.
//
// Stated limit: for scp-like forms, if `destination` is not an SSH target
// valido (es. contiene un carattere che OpenSSH stesso rifiuta nello
// username), `ssh -G` fallisce e la funzione ritorna None — non e' un'
// assenza di prova sull'host, e' l'assenza dell'oggetto da confrontare.
// Il test che usa queste funzioni tratta None come "nessuna concordanza da
// verificare", mai come "concordanza silenziosa".

/// Legge un campo (`host`, `path`, ...) dall'output di `git credential
/// fill` per `url`. None se Git stesso non riesce a interpretare l'URL.
fn credential_fill_field(url: &str, field: &str) -> Option<String> {
    use std::io::Write;
    use std::process::Stdio;

    let mut child = Command::new("git")
        .args(["-c", "credential.helper="])
        .args([
            "-c",
            "credential.helper=!f() { echo username=probe; echo password=probe; }; f",
        ])
        .args(["credential", "fill"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    child
        .stdin
        .take()?
        .write_all(format!("url={url}\n\n").as_bytes())
        .ok()?;
    let output = child.wait_with_output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let prefix = format!("{field}=");
    text.lines()
        .find_map(|l| l.strip_prefix(prefix.as_str()).map(str::to_string))
}

/// Captures the SSH "destination" that Git would REALLY pass to the ssh command
/// per `url` (scp-like o ssh://), senza mai aprire una connessione: il
/// ssh command is replaced with a script that prints its first
/// argomento su stderr e muore subito. `git ls-remote` fallisce SEMPRE (lo
/// script non implementa alcun protocollo git) — e' il fallimento atteso,
/// il dato utile e' nello stderr catturato prima di quel fallimento.
fn ssh_destination_for(url: &str) -> Option<String> {
    let output = Command::new("git")
        .env(
            "GIT_SSH_COMMAND",
            r#"sh -c 'echo "GATE_SSH_DEST:$1" >&2; exit 1' --"#,
        )
        .args(["ls-remote", url])
        .output()
        .ok()?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    stderr
        .lines()
        .find_map(|l| l.strip_prefix("GATE_SSH_DEST:").map(str::to_string))
}

/// Hostname che SSH risolverebbe per `destination` (`[user@]host`),
/// interrogando la configurazione effettiva di SSH (`-G`) senza mai
/// connettersi. None se SSH stesso rifiuta la destination.
fn ssh_resolved_host(destination: &str) -> Option<String> {
    let output = Command::new("ssh")
        .args(["-G", destination])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .find_map(|l| l.strip_prefix("hostname ").map(|h| h.trim().to_string()))
}

/// Rimuove una porta finale (":NNNN") da un host/autorita', se presente.
fn strip_port(host: &str) -> &str {
    host.rsplit_once(':').map(|(h, _)| h).unwrap_or(host)
}

/// Autorita' (solo hostname, senza porta) che GIT contatterebbe DAVVERO per
/// `url`, secondo Git/SSH stessi. None se Git non ha un'opinione
/// utilizzabile: uno scheme che ne' il credential subsystem ne' SSH
/// coprono, o un URL che nessuno dei due sa interpretare affatto.
///
/// Riconsegna (due giri, non uno): un primo giro aveva reso questa
/// funzione case-INSENSITIVE sullo scheme (misurato con `git credential
/// fill` su "HTTPS://...": risponde host=github.com). Sembrava corretto —
/// ma quella misura guardava il CREDENTIAL SUBSYSTEM, non il vero
/// dispatch del trasporto. Verificato *anche* quello (nessuna rete: fallisce
/// PRIMA di ogni I/O): `git ls-remote 'HTTPS://127.0.0.1:1/x'` -> "git:
/// 'remote-HTTPS' is not a git command"; con lo scheme minuscolo verso lo
/// stesso indirizzo, Git TENTA davvero la connessione ("Failed to
/// connect"). Il vero trasporto di Git cerca un remote helper chiamato
/// `git-remote-<scheme ESATTO>`, e solo `git-remote-https`/`-ssh`
/// minuscoli sono built-in: uno scheme con case diverso non produce MAI
/// un fetch riuscito, qualunque cosa dica il credential subsystem (che
/// serve solo al lookup delle credenziali, non al dispatch del trasporto).
/// `credential fill` e il trasporto reale sono due sotto-sistemi diversi
/// di Git, e qui NON concordano fra loro. La proprieta' che questo file
/// deve misurare e' "l'host che Git contatterebbe per un fetch reale", non
/// "l'host che il credential subsystem crede di dover cercare" — quindi lo
/// scheme resta case-SENSITIVE qui, ed e' `canonical_remote` (sopra) che
/// e' stato corretto per allinearsi, non questa funzione.
fn git_authority_for(url: &str) -> Option<String> {
    if url.starts_with("https://") {
        return credential_fill_field(url, "host").map(|h| strip_port(&h).to_string());
    }
    if url.starts_with("ssh://") {
        let dest = ssh_destination_for(url)?;
        return ssh_resolved_host(&dest);
    }
    // forma scp-like: nessuno scheme ("https://"/"ssh://" gia' esclusi
    // sopra) — valida SOLO se non c'e' un '/' prima del ':' (altrimenti il
    // ':' e' nel path, non separa host) e l'URL non ha comunque un "://"
    // altrove (uno scheme sconosciuto o mal capitalizzato come "HTTPS://"
    // o "file://" non e' scp-like solo perche' contiene un ':'). Stessa
    // condizione di canonical_remote: non e' una coincidenza, e' l'unico
    // modo per cui la domanda "Git la tratterebbe
    // come SSH?" ha senso per questa forma.
    let colon = url.find(':')?;
    if url[..colon].contains('/') || url[colon..].starts_with("://") {
        return None;
    }
    let dest = ssh_destination_for(url)?;
    ssh_resolved_host(&dest)
}

// ---- provenienza dei ref: il gate si fida solo se puo' provarla -----------

/// First quoted field in `s` (the branch/ref name in a line of
/// FETCH_HEAD: `branch 'main' of <url>`). I nomi di branch git non contengono
/// quotes, so the first pair delimits the name.
fn first_quoted(s: &str) -> Option<&str> {
    let a = s.find('\'')?;
    let b = s[a + 1..].find('\'')?;
    Some(&s[a + 1..a + 1 + b])
}

/// Provenance of the `refs/remotes/upstream/*` refs that the gate uses as a bound
/// negativo (`HEAD --not <ref>`) per classificare i commit "nostri".
///
/// Autenticare l'URL del remote (la CONFIGURAZIONE) NON basta: `git remote
/// set-url` cambia la configurazione ma NON ripulisce i ref gia' scaricati,
/// che restano quelli presi dal remote precedente. L'URL oggi corretto non
/// prova la provenienza dei ref che quell'URL non ha mai scaricato: un ref
/// stale puo' rendere raggiungibile un commit vietato da `refs/remotes/upstream/*`
/// => il commit e' classificato "upstream" => non ispezionato => NASCOSTO.
/// Misurato: dopo un `set-url`, un ref stale del remote di prima nasconde un
/// commit vietato — un commit selezionato e zero colpe.
///
/// Prova LOCALE, senza rete: l'unico tracciamento che git lascia del remote da
/// cui un ref e' stato scaricato e' il file FETCH_HEAD, scritto a ogni
/// `git fetch`. Ogni riga registra `<sha> ... <branch> 'NAME' of <url>`. Se
/// l'URL registrato e' quello upstream atteso E ogni ref che il gate usa e'
/// elencato in quel FETCH_HEAD con lo STESSO sha, i ref sono provati come
/// provenienti dal remote dichiarato. Se manca FETCH_HEAD, se l'URL non
/// corrisponde, o se un ref non e' coperto (fetch parziale / FETCH_HEAD
/// sovrascritto da un altro remote) o ha sha diverso (ref riposizionato dopo
/// l'ultima fetch provata), la provenienza NON e' provata: il gate FALLISCE
/// dicendolo, non indovina, non degrada.
///
/// L'operatore soddisfa la condizione con `git fetch upstream` (fetch piena
/// dal remote attualmente configurato), che rinfresca ref + FETCH_HEAD dallo
/// STESSO url. Un gate che facesse lui il fetch dipenderebbe dalla rete e
/// cadrebbe a caso: il gate PRETENDE la condizione locale e dice come
/// soddisfarla.
///
/// A missing FETCH_HEAD, stated IN FULL. The subtle cause that deserves the name:
/// FETCH_HEAD e' PER-WORKTREE, i ref `refs/remotes/upstream/*` sono CONDIVISI
/// da tutti i checkout del repo. Un gate girato in un worktree dove nessuna
/// fetch e' mai stata fatta vede i ref (scaricati da un altro checkout) ma non
/// puo' provarne la provenienza — e un gate che non puo' provarla non passa
/// verde per assenza di ispezione. Il rimedio ha un POSTO preciso: la fetch va
/// fatta NEL checkout dove gira il gate, perche' quella fatta nel checkout
/// principale scrive il FETCH_HEAD del principale e questo resta senza prova
/// (misurato: gate rosso nel worktree nuovo, verde nel principale, stesso
/// repo). Non e' un difetto di sanificazione ne' nei ref: e' una condizione
/// locale mancante, e ora e' detta.
fn msg_fetch_head_assente(fh_path: &Path) -> String {
    format!(
        "FETCH_HEAD assente ({}): nessuna fetch e' mai stata registrata in QUESTO \
         checkout. FETCH_HEAD e' per-worktree mentre i ref refs/remotes/upstream/* sono \
         condivisi fra tutti i checkout del repo: i ref si vedono anche senza una fetch \
         locale, la loro PROVENIENZA no — e un gate che non puo' provarla non passa \
         verde per assenza di ispezione. Rimedio: `git fetch upstream` NEL checkout \
         dove gira il gate (farla nel checkout principale scrive il FETCH_HEAD del \
         principale e lascia questo senza prova). Non e' un difetto di sanificazione \
         ne' nei ref: e' una condizione locale mancante, detta invece di nascosta.",
        fh_path.display()
    )
}

/// `expected_canonical` e' la forma "host/owner/repo" attesa (la stessa del
/// controllo di URL di config). Ritorna `Ok(())` se ogni ref e' provato,
/// `Err(failures)` altrimenti.
fn provenienza_refs_provata(root: &Path, expected_canonical: &str) -> Result<(), Vec<String>> {
    // Refs the gate uses: refs/remotes/upstream/* -> name -> sha.
    let out = git(
        root,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            "refs/remotes/upstream",
        ],
    );
    let mut refs: BTreeMap<String, String> = BTreeMap::new();
    for line in out.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut it = line.splitn(2, ' ');
        let rname = it.next().unwrap_or("");
        let sha = it.next().unwrap_or("");
        if rname.is_empty() || sha.is_empty() {
            continue;
        }
        let name = rname
            .strip_prefix("refs/remotes/upstream/")
            .unwrap_or(rname);
        refs.insert(name.to_string(), sha.to_string());
    }
    if refs.is_empty() {
        // Il gate ha gia' assertito refs non-vuoto prima di chiamare; se qui e'
        // empty, provenance is still not applicable: fail, do not pass.
        return Err(vec![
            "nessun ref refs/remotes/upstream/*: il criterio 'nostro vs upstream' non e' \
             applicabile"
                .into(),
        ]);
    }

    // FETCH_HEAD: path robusto anche in worktree (common dir).
    let fh_rel = git(root, &["rev-parse", "--git-path", "FETCH_HEAD"])
        .trim()
        .to_string();
    let fh_path = if Path::new(&fh_rel).is_absolute() {
        PathBuf::from(&fh_rel)
    } else {
        root.join(&fh_rel)
    };
    let content = match fs::read(&fh_path) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(vec![msg_fetch_head_assente(&fh_path)]);
        }
        Err(e) => {
            return Err(vec![format!(
                "FETCH_HEAD presente ma non leggibile ({}): {e}. La provenienza dei ref \
                 non e' provata: il gate non prende la parola di un file che non riesce ad \
                 aprire. Verifica i permessi, o ricrea la fetch con `git fetch upstream`.",
                fh_path.display()
            )]);
        }
    };

    // FETCH_HEAD -> name -> (sha, canonical url). A line without ` of <url>`
    // (fetch di un oggetto diretto, senza ref) non prova un ref: la si salta.
    let mut fh: BTreeMap<String, (String, Option<String>)> = BTreeMap::new();
    for raw in content.lines() {
        let fields: Vec<&str> = raw.split('\t').collect();
        if fields.is_empty() {
            continue;
        }
        let sha = fields[0].trim();
        let last = *fields.last().unwrap_or(&"");
        let url = match raw.rsplit_once(" of ") {
            Some((_, u)) => u.trim(),
            None => continue,
        };
        let name = match first_quoted(last) {
            Some(n) => n,
            None => continue,
        };
        if sha.is_empty() {
            continue;
        }
        fh.entry(name.to_string())
            .or_insert((sha.to_string(), canonical_remote(url)));
    }

    // Ogni ref usato deve essere provato: presente in FETCH_HEAD, stesso sha,
    // dal remote atteso. Il primo ref non provato basta a cadere; si
    // raccolgono fino a 5 esempi piu' un conteggio per un messaggio leggibile.
    let mut fail: Vec<String> = Vec::new();
    let mut nfail: usize = 0;
    for (name, ref_sha) in &refs {
        match fh.get(name) {
            None => {
                nfail += 1;
                if fail.len() < 5 {
                    fail.push(format!(
                        "ref refs/remotes/upstream/{name} non e' in FETCH_HEAD: provenienza non \
                         provata (fetch parziale o FETCH_HEAD sovrascritto da un altro remote). \
                         Esegui `git fetch upstream`."
                    ));
                }
            }
            Some((fh_sha, canonical)) => {
                if fh_sha != ref_sha {
                    nfail += 1;
                    if fail.len() < 5 {
                        fail.push(format!(
                            "ref refs/remotes/upstream/{name}: sha nel ref ({ref_sha}) != sha in \
                             FETCH_HEAD ({fh_sha}): il ref e' stato riposizionato dopo l'ultima \
                             fetch provata. Esegui `git fetch upstream`."
                        ));
                    }
                }
                match canonical {
                    None => {
                        nfail += 1;
                        if fail.len() < 5 {
                            fail.push(format!(
                                "ref refs/remotes/upstream/{name}: URL di provenienza in \
                                 FETCH_HEAD non interpretabile come host/owner/repo (atteso \
                                 {expected_canonical}). Un URL non riconoscibile — scheme non \
                                 ammesso o forma ambigua — e' un fail, non un degrade: esegui \
                                 `git fetch upstream` dal remote attualmente configurato."
                            ));
                        }
                    }
                    Some(c) if c != expected_canonical => {
                        nfail += 1;
                        if fail.len() < 5 {
                            fail.push(format!(
                                "ref refs/remotes/upstream/{name}: provenienza {c} != upstream \
                                 atteso {expected_canonical}. `git remote set-url` cambia la \
                                 configurazione ma non i ref gia' scaricati, che restano del \
                                 remote precedente — l'URL oggi corretto non prova la provenienza \
                                 dei ref che quell'URL non ha mai scaricato. Esegui `git fetch \
                                 upstream` dal remote attualmente configurato."
                            ));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    if fail.is_empty() {
        Ok(())
    } else {
        if nfail > fail.len() {
            fail.push(format!(
                "... ({nfail} ref totali senza provenienza provata)"
            ));
        }
        Err(fail)
    }
}

/// Un needle vietato col suo PERCHE' e il regime di case.
/// `ci = true`  => confronto case-insensitive (trailer/firme/marker: il
///                trailer git `co-authored-by` vale in ogni casing).
/// `ci = false` => case-sensitive (l'handle dell'operatore: il suo minuscolo
///                 non e' l'handle, vedi `op_handle`).
struct Vietato {
    needle: String,
    perche: &'static str,
    ci: bool,
}

// ---- needle vietati (costruiti a frammenti) --------------------------------

/// AI attribution in commit bodies. The most important class, and the most
/// difficile: vive nella STORIA (git log), non nei file. Guardare solo i
/// file la manca. I commit upstream pubblici prima del fork NON sono nostri
/// and must not fail the gate: see the criterion in the class 1 test.
fn ai_vietati() -> Vec<Vietato> {
    vec![
        Vietato {
            needle: joined(&["Co-", "Authored-", "By"]),
            perche: "trailer git di co-autoria AI nel corpo del commit",
            ci: true,
        },
        Vietato {
            needle: joined(&["Generated", " with"]),
            perche: "firma di generazione AI nel corpo del commit",
            ci: true,
        },
        Vietato {
            needle: String::from("\u{1F916}"),
            perche: "emoji del robot (attribuzione AI) nel corpo del commit",
            ci: true,
        },
    ]
}

/// Handle dell'operatore come PAROLA ISOLATA nel sorgente Rust. Si cerca la
/// parola isolata, non la sottostringa: un'occorrenza dentro una parola
/// piu' lunga, o attaccata a underscore/cifre, non e' leak.
fn op_handle() -> String {
    joined(&["D", "A", "G"])
}

/// Internal audit markers that do not belong to the tracked release notes
/// (.release/*.md): the register excludes them from the public tree.
fn audit_vietati() -> Vec<Vietato> {
    vec![
        Vietato {
            needle: joined(&["merge", "-feature-", "register"]),
            perche: "marker del register di merge (audit interno) in note di release",
            ci: true,
        },
        Vietato {
            needle: joined(&["APPROVE", ":"]),
            perche: "marker di verdetto del register (audit interno) in note di release",
            ci: true,
        },
    ]
}

// ---- scansione -------------------------------------------------------------

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// "parola isolata": needle con confini che non sono word-byte (alphanum o
/// underscore) ai due lati. Cosi' le sottostringhe attaccate non matchano.
fn has_isolated(haystack: &str, needle: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || h.len() < n.len() {
        return false;
    }
    let mut from = 0usize;
    while let Some(rel) = h[from..].windows(n.len()).position(|w| w == n) {
        let abs = from + rel;
        let before_ok = abs == 0 || !is_word_byte(h[abs - 1]);
        let after_idx = abs + n.len();
        let after_ok = after_idx >= h.len() || !is_word_byte(h[after_idx]);
        if before_ok && after_ok {
            return true;
        }
        from = abs + n.len();
    }
    false
}

/// Colpe di un file di testo (rel path + byte). Un byte NUL => binario
/// inatteso in un file di testo: COLPEVOLE, non saltato (mai verde per
/// assenza di ispezione). `isolated` decide se il needle va cercato come
/// parola isolata o come sottostringa.
fn scan_text(rel: &str, bytes: &[u8], vietati: &[Vietato], isolated: bool) -> Vec<String> {
    let mut out = Vec::new();
    if bytes.contains(&0u8) {
        out.push(format!(
            "{rel}: file binario (byte NUL) in un file di testo atteso — ispezionare, non saltare"
        ));
        return out;
    }
    let text = String::from_utf8_lossy(bytes);
    for (i, line) in text.lines().enumerate() {
        for v in vietati {
            let hit = if isolated {
                has_isolated(line, &v.needle)
            } else if v.ci {
                contains_ci(line, v.needle.as_str())
            } else {
                line.contains(v.needle.as_str())
            };
            if hit {
                out.push(format!("{rel}:{}: {}", i + 1, v.perche));
            }
        }
    }
    out
}

/// Ispezione della storia "nostra": i commit raggiungibili da HEAD ma non da
/// alcun ref `refs/remotes/upstream/*` (`HEAD --not <ref>`), con i corpi
/// scansionati per attribuzione AI. Log in una sola invocazione:
/// `%H%x00%B%x00` separa hash e corpo con NUL (il corpo e' NUL-free, lo split
/// is robust); `--not` applies every upstream ref as a negative bound
/// (esclusione ancestry): un commit raggiungibile da HEAD e da qualsiasi ref
/// upstream e' upstream, non nostro. Estratta in funzione perche' il controllo
/// negativo deve esercitare la STESSA ispezione su un fixture, non una copia.
fn ispeziona_storia(root: &Path, upstream_refs: &[String]) -> (usize, Vec<String>) {
    let mut log_args: Vec<&str> = vec!["log", "HEAD", "--not"];
    for r in upstream_refs {
        log_args.push(r.as_str());
    }
    log_args.push("--format=%H%x00%B%x00");
    let raw = git(root, &log_args);

    let parts: Vec<&str> = raw.split('\0').collect();
    let needles = ai_vietati();
    let mut colpe: Vec<String> = Vec::new();
    let mut visti = 0usize;
    let mut i = 0;
    while i + 1 < parts.len() {
        let sha = parts[i].trim();
        let body = parts[i + 1];
        i += 2;
        if sha.is_empty() {
            continue;
        }
        visti += 1;
        // I needle di attribuzione AI sono case-insensitive (ci = true): un
        // trailer `co-authored-by` in minuscolo morde quanto `Co-Authored-By`.
        let hit: Vec<&str> = needles
            .iter()
            .filter(|n| {
                if n.ci {
                    contains_ci(body, n.needle.as_str())
                } else {
                    body.contains(n.needle.as_str())
                }
            })
            .map(|v| v.perche)
            .collect();
        if !hit.is_empty() {
            let short = &sha[..12.min(sha.len())];
            let subj = body.lines().next().unwrap_or("").trim();
            colpe.push(format!(
                "commit NOSTRO {short} «{subj}»: {}",
                hit.join("; ")
            ));
        }
    }
    (visti, colpe)
}

// ---- CLASS 1: AI attribution in the fork HISTORY ----------------------

#[test]
fn classe1_attribuzione_ai_assente_dalla_storia_del_fork() {
    let root = repo_root();

    // REMOTE AUTHENTICATION before trusting it. The gate excludes commits
    // raggiungibili da refs/remotes/upstream/*: se quel remote punta altrove
    // (un fork, un mirror, un repo sbagliato), l'insieme dei commit "nostri" e'
    // WRONG — not empty, but measured against the wrong reference.
    // Once the empty check passes, the comparison would run against the remote
    // sbagliato e un commit con attribuzione AI resterebbe nascosto (presente
    // nel remote sbagliato => classificato "upstream" => non ispezionato). L'URL
    // del remote deve corrispondere al repository upstream atteso: il criterio
    // e' la costante UPSTREAM_HOST/UPSTREAM_REPO, scritta qui nel test, non
    // assunta dall'ambiente. Se non corrisponde, il gate FALLISCE dicendo
    // perche' — non prova a indovinare, non degrada silenziosamente. Questo
    // precede la raccolta dei ref: l'autenticazione avviene prima che un
    // qualsiasi ref venga consultato, quindi lo stato di fetch e' irrilevante
    // per il gate fissato (un remote sbagliato cade all'URL, non ai ref).
    let upstream_url = match Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["remote", "get-url", "upstream"])
        .output()
    {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
        Ok(o) => panic!(
            "il remote 'upstream' non esiste o 'git remote get-url' e' fallito (status {}): {}. \
             Il criterio 'nostro vs upstream' non e' applicabile senza un remote upstream \
             autenticato. Il gate non passa verde per assenza di ispezione.",
            o.status,
            String::from_utf8_lossy(&o.stderr)
        ),
        Err(e) => panic!("git non eseguibile: {e}"),
    };
    let upstream_url = upstream_url.trim();
    let canonical = canonical_remote(upstream_url).unwrap_or_else(|| {
        panic!(
            "URL del remote 'upstream' non interpretabile come host/owner/repo: \
             {upstream_url:?}. Il gate non degrada su un remote di forma ignota: un \
             URL non riconoscibile e' un fail, non un silenzio."
        );
    });
    let expected = format!("{}/{}", UPSTREAM_HOST, UPSTREAM_REPO);
    assert!(
        canonical == expected,
        "il remote 'upstream' non e' il repository upstream atteso: trovato {canonical:?} \
         (URL {upstream_url:?}), atteso {expected:?}. Un remote che punta altrove — un fork, \
         un mirror, un repo sbagliato — rende l'insieme dei commit 'nostri' SBAGLIATO: superata \
         la guardia sul vuoto, il confronto avviene contro il riferimento sbagliato e un commit \
         con attribuzione AI resta nascosto (presente nel remote sbagliato => classificato \
         'upstream' => non ispezionato). Correggi il remote con `git remote set-url upstream \
         <URL atteso>`. Il gate non prova a indovinare e non degrada silenziosamente."
    );

    // CRITERIO (dichiarato): un commit e' "nostro" se e' raggiungibile da
    // HEAD ma NON da alcun ref remotizzato di upstream
    // (refs/remotes/upstream/*), non solo da upstream/main. Usa l'ancestry di
    // git — verita' di terra, non euristiche su autore o data.
    //
    // PERCHE' TUTTI I REF E NON SOLO upstream/main. I commit di release
    // upstream fuori dal ramo principale — backport su rami release/0.144,
    // [0.146], tag di release che vivono su rami di manutenzione — entrano
    // nella storia del fork via merge ma NON stanno su upstream/main.
    // Excluding them only via upstream/main would attribute them to us: false
    // positivo, il guardiano accusa l'innocente. Escludere TUTTI i ref
    // remotizzati di upstream restituisce a chi di diritto i commit di
    // release che stanno su un ramo remotizzato (release/0.144, 0.146, …).
    // Non copre, e non promette di coprire, i commit di release raggiungibili
    // SOLO da un tag, senza alcun ramo remotizzato che li contenga: quelli
    // stay classified as "ours" — a declared false positive, see RESIDUO
    // sotto. Dire "li restituisce tutti a chi di diritto" prometterebbe piu'
    // di cio' che il codice mantiene: il gate non restituisce ogni commit di
    // release a chi di diritto, restituisce quelli sui rami remotizzati e
    // flagga (non nasconde) gli altri.
    //
    // Questo non puo' mai escludere un commit NOSTRO: non pubblichiamo su
    // upstream (siamo un fork downstream), quindi un nostro commit non e'
    // raggiungibile da refs/remotes/upstream/*. L'allargamento rimuove solo
    // falsi positivi, non introduce falsi negativi.
    //
    // RESIDUO DICHIARATO (verso d'errore scelto): un commit upstream
    // raggiungibile SOLO da un tag — non da alcun ramo remotizzato — resterebbe
    // classified as "ours". It is a FALSE POSITIVE: the gate goes red,
    // l'operatore verifica, vede che e' upstream, lo smista. Si sceglie questo
    // direction (a false positive that asks for a human check) rather than the false
    // negativo (un commit nostro escluso e una traccia che esce): il gate
    // exists so traces do not ship, and a false positive can be cleared by a
    // person, while a false negative never can. Tags are not excluded
    // proprio per non allargare il verso sbagliato: distinguere un tag upstream
    // da uno nostro e' fragile, e in dubbio si flagga.
    //
    // Perche' non autore: il merge commit che porta upstream e' comunque
    // nostro (autore del fork), e upstream contribuisce con email eterogenee
    // — l'autore e' un proxy, non la verita'. Perche' non data: la data del
    // fork non e' un confine netto (mergiamo upstream continuamente).
    // L'ancestry lo e': un commit o sta nella storia pubblicata da upstream
    // (qualsiasi suo ramo remotizzato), o e' nostro.
    //
    // Dipendenza: almeno un ref refs/remotes/upstream/* deve esistere
    // (`git fetch upstream`). Se non c'e' neanche uno, il gate FALLISCE: il
    // criterion does not apply and the check must not pass for lack of inspection.
    let upstream_refs: Vec<String> = git(
        &root,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/remotes/upstream",
        ],
    )
    .lines()
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty())
    .collect();
    assert!(
        !upstream_refs.is_empty(),
        "nessun ref refs/remotes/upstream/* presente: il criterio 'nostro vs upstream' \
         non e' applicabile. Esegui `git fetch upstream`. Il gate non passa verde \
         per assenza di ispezione."
    );

    // PROVENIENZA DEI REF (dati), non solo dell'URL (config). L'autenticazione
    // dell'URL sopra dimostra solo che la CONFIGURAZIONE punta al remote atteso:
    // does NOT show that the refs `refs/remotes/upstream/*` have been downloaded FROM
    // quel remote. `git remote set-url` cambia la configurazione ma NON
    // ripulisce i ref gia' scaricati, che restano del remote precedente: l'URL
    // oggi corretto non prova la provenienza dei ref che quell'URL non ha mai
    // scaricato. Un ref stale puo' rendere raggiungibile un commit vietato da
    // `refs/remotes/upstream/*` => classificato "upstream" => non ispezionato =>
    // NASCOSTO (misurato: un commit selezionato, zero colpe). Il gate si fida
    // dei ref solo se puo' provarne la provenienza (FETCH_HEAD: stesso url
    // atteso + stesso sha per ogni ref); se non puo', CADE dicendolo — non
    // indovina, non degrada. Prova locale, no rete: l'operatore soddisfa con
    // `git fetch upstream`.
    let expected_canonical = format!("{}/{}", UPSTREAM_HOST, UPSTREAM_REPO);
    if let Err(prov) = provenienza_refs_provata(&root, &expected_canonical) {
        panic!(
            "la provenienza dei ref refs/remotes/upstream/* NON e' provata: il gate non si fida \
             di ref la cui origine non puo' dimostrare. L'URL del remote (config) e' quello atteso \
             ma i ref non risultano scaricati da esso — `git remote set-url` cambia la \
             configurazione, non i ref gia' scaricati, che restano del remote precedente. Un ref \
             stale puo' nascondere un commit vietato (classificato 'upstream' => non ispezionato): \
             un commit selezionato e zero colpe. Prova locale, no rete: ogni ref deve essere in \
             FETCH_HEAD, dal remote atteso, con lo stesso sha. L'operatore soddisfa la condizione \
             con `git fetch upstream` (fetch piena dal remote attualmente configurato).\n  {}",
            prov.join("\n  ")
        );
    }

    // Ispezione della storia "nostra" (HEAD --not <refs/remotes/upstream/*>):
    // log --format NUL-separated, scan dei needle di attribuzione AI. La
    // logica e' in `ispeziona_storia` per condividerla con il controllo negativo,
    // che deve esercitare la STESSA ispezione su un fixture.
    let (visti, colpe) = ispeziona_storia(&root, &upstream_refs);

    // DIFETTO 1 — il gate non passa verde perche' l'insieme e' vuoto. Questo e'
    // il punto piu' insidioso: un test che itera su niente passa sempre, e un
    // gate anti-verde-vuoto che diventa verde-vuoto e' il fallimento piu'
    // istruttivo. Un insieme vuoto di commit "nostri" NON e' successo: e'
    // l'impossibilita di misurare, e va detta.
    //
    // Cause: (1) un ref upstream e' andato oltre HEAD (ref stallo / fetch non
    //   aggiornato) — HEAD e' antenato di un ref upstream, quindi
    //   `HEAD --not <upstream>` seleziona zero commit;
    // (2) HEAD non ha diverguto da upstream, cioe' non ci sono commit nostri
    //   da sanificare — situazione legittima ma che il gate non puo' assumere;
    // (3) il selettore non seleziona (ref sbagliati, refspaces mutati).
    // In tutti i casi il gate non ha guardato nulla: lo dichiara e fallisce.
    assert!(
        visti > 0,
        "l'insieme dei commit da ispezionare (HEAD --not <refs/remotes/upstream/*>) \
         e' vuoto: il gate ha iterato su nulla e non ha guardato nessun commit. \
         Non e' un successo, e' l'impossibilita di misurare. Cause possibili: \
         (1) un ref upstream e' andato oltre HEAD (ref stallo): HEAD e' antenato \
         di un ref upstream e `HEAD --not <upstream>` seleziona zero commit — \
         esegui `git fetch upstream` e verifica; (2) HEAD non ha diverguto da \
         upstream, nessun commit nostro da sanificare; (3) il selettore non \
         seleziona (refspaces mutati). Un insieme vuoto va detto, non passato."
    );

    assert!(
        colpe.is_empty(),
        "la storia del fork (HEAD --not <refs/remotes/upstream/*>) non deve contenere \
         attribuzione AI:\n  {}",
        colpe.join("\n  ")
    );
}

// ---- CLASS 2: operator handle in the Rust sources --------------------

/// Narrowest-possible class 2 exemption: one exact line of one upstream
/// file, where the handle string appears as the directed-acyclic-graph
/// acronym inside an upstream comment, not as a person. The match is on the
/// whole trimmed line, so any other occurrence of the handle — a different
/// line of the same file, an edit of this comment, the same line anywhere
/// else — still counts and keeps the gate red.
fn upstream_acronym_exempt(rel: &str, line: &str, handle: &str) -> bool {
    rel == "codex-rs/code-mode-protocol/src/json_schema_types.rs"
        && line.trim()
            == format!(
                "// Bound repeated refs and {} fan-out separately from cycle depth so one",
                handle
            )
}

#[test]
fn classe2_handle_operatore_assente_dal_rust_tracciato() {
    let root = repo_root();
    let handle = op_handle();
    let tracked: Vec<String> = git(&root, &["ls-files"])
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| s.ends_with(".rs"))
        .collect();
    let mut per_file: BTreeMap<String, usize> = BTreeMap::new();
    let mut binari: Vec<String> = Vec::new();
    for rel in &tracked {
        let path = root.join(rel);
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                binari.push(format!("{rel}: non leggibile: {e}"));
                continue;
            }
        };
        if bytes.contains(&0u8) {
            binari.push(format!(
                "{rel}: file binario (byte NUL) in un sorgente .rs — ispezionare, non saltare"
            ));
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        let mut n = 0usize;
        for line in text.lines() {
            if upstream_acronym_exempt(rel, line, &handle) {
                continue;
            }
            if has_isolated(line, &handle) {
                n += 1;
            }
        }
        if n > 0 {
            *per_file.entry(rel.clone()).or_insert(0) += n;
        }
    }
    let mut colpe: Vec<String> = binari;
    for (rel, n) in &per_file {
        colpe.push(format!(
            "{rel}: {n}x handle dell'operatore come parola isolata"
        ));
    }
    assert!(
        colpe.is_empty(),
        "il sorgente Rust tracciato non deve contenere l'handle dell'operatore come parola isolata:\n  {}",
        colpe.join("\n  ")
    );
}

// ---- CLASS 3: internal audit markers in the release notes ---------------

#[test]
fn classe3_marker_audit_assenti_dalle_release_notes() {
    let root = repo_root();
    let vietati = audit_vietati();
    let tracked: Vec<String> = git(&root, &["ls-files"])
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| s.starts_with(".release/") && s.ends_with(".md"))
        .collect();
    let mut colpe: Vec<String> = Vec::new();
    for rel in &tracked {
        let path = root.join(rel);
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                colpe.push(format!("{rel}: non leggibile: {e}"));
                continue;
            }
        };
        colpe.extend(scan_text(rel, &bytes, &vietati, false));
    }
    assert!(
        colpe.is_empty(),
        "le note di release tracciate (.release/*.md) non devono contenere marker di audit interni:\n  {}",
        colpe.join("\n  ")
    );
}

// ---- il guardiano del guardiano: i motivi mordano ancora -------------------

#[test]
fn i_motivi_mordano_ancora() {
    // Se qualcuno svuotasse i needle, i test sopra passerebbero sempre: verde
    // per assenza di controlli invece che per assenza di tracce. Qui si prova
    // che i motivi mordano su testo costruito, e che NON mordano i casi
    // legittimi (falsi positivi). Un guardiano che grida al lupo si smette
    // di ascoltarlo.
    let handle = op_handle();

    // handle: parola isolata morde.
    let bad_rs = format!("design directive 2026-05-15: {handle} observed Nilo stuck");
    assert!(
        has_isolated(&bad_rs, &handle),
        "l'handle deve riconoscere la parola isolata"
    );
    // handle: sottostringa NON isolata NON morde (falsi positivi).
    for ok in ["DAGGER", "FOO_DAG_BAR", "CDAG", "myDAG2"] {
        assert!(
            !has_isolated(ok, &handle),
            "falso positivo su sottostringa non isolata: {ok}"
        );
    }
    // handle resta CASE-SENSITIVE: "dag" minuscolo (directed acyclic graph,
    // struttura dati comune in codice reale) NON e' l'handle dell'operatore e
    // non deve mordere. Questa e' l'asimmetria voluta dal difetto 2: i
    // trailer/firme diventano case-insensitive, l'handle no — altrimenti il
    // guardiano griderebbe al lupo su ogni grafo di dipendenze.
    assert!(
        !has_isolated("let dag = build_dag();", &handle),
        "l'handle e' case-sensitive: 'dag' minuscolo non e' un leak"
    );

    // The class 2 exemption must stay a one-line exemption, not a
    // file-level allowlist: only the exact upstream comment line in the
    // exact upstream file is exempt, while the same handle on any other
    // line of that same file, on an edited version of the line, or in any
    // other file still counts.
    let exempt_file = "codex-rs/code-mode-protocol/src/json_schema_types.rs";
    let upstream_line = format!(
        "// Bound repeated refs and {} fan-out separately from cycle depth so one",
        handle
    );
    assert!(
        upstream_acronym_exempt(exempt_file, &upstream_line, &handle),
        "the exemption must cover exactly the known upstream comment line"
    );
    assert!(
        !upstream_acronym_exempt(
            exempt_file,
            &format!("// ask {handle} about the fan-out budget"),
            &handle
        ),
        "the exemption must NOT cover a different line of the same file"
    );
    assert!(
        !upstream_acronym_exempt(exempt_file, &format!("{upstream_line} plus one"), &handle),
        "the exemption must NOT cover an edited version of the line"
    );
    assert!(
        !upstream_acronym_exempt("codex-rs/fork-gate/src/lib.rs", &upstream_line, &handle),
        "the exemption must NOT cover the same line in another file"
    );

    // attribuzione AI: tutti i needle mordono nel corpo di un commit.
    let ai = ai_vietati();
    let bad_body = format!(
        "fix: x\n\n{}: Any Assistant <noreply@example.com>\n{} [tool]\n{}\n",
        ai[0].needle, ai[1].needle, ai[2].needle
    );
    assert!(
        ai.iter().all(|v| bad_body.contains(v.needle.as_str())),
        "ogni needle di attribuzione AI deve mordere"
    );
    // attribuzione AI: i needle mordono anche in casing NON canonico. Un
    // trailer scritto in minuscolo da un tool diverso (`co-authored-by`) o in
    // maiuscolo (`CO-AUTHORED-BY`, `GENERATED WITH`) deve cadere nel gate:
    // e' proprio il caso che il gate case-sensitive lasciava passare.
    assert!(
        contains_ci("co-authored-by: any assistant <x@y>", ai[0].needle.as_str()),
        "co-authored-by (minuscolo) deve mordere: confronto case-insensitive"
    );
    assert!(
        contains_ci("CO-AUTHORED-BY: x", ai[0].needle.as_str()),
        "CO-AUTHORED-BY (maiuscolo) deve mordere"
    );
    assert!(
        contains_ci("GENERATED WITH a tool", ai[1].needle.as_str()),
        "GENERATED WITH (maiuscolo) deve mordere"
    );

    // marker di audit: tutti i needle mordono in una riga di release.
    let am = audit_vietati();
    let bad_release = format!(
        "release: {} {}verdict:codex-vl-x\n",
        am[0].needle, am[1].needle
    );
    assert!(
        am.iter().all(|v| bad_release.contains(v.needle.as_str())),
        "ogni needle di audit deve mordere"
    );
    // marker di audit: mordono anche in casing diverso (marker scritti a mano
    // maiuscolo/minuscolo).
    assert!(
        contains_ci("merge-FEATURE-register:verdetto", am[0].needle.as_str()),
        "merge-feature-register in casing misto deve mordere"
    );
    assert!(
        contains_ci("verdetto approve: ok", am[1].needle.as_str()),
        "approve: (minuscolo) deve mordere"
    );

    // Autenticazione del remote: il criterio morde su un remote sbagliato e
    // NON morde su quello giusto (entrambi i protocolli). Un remote che punta
    // al nostro fork invece che a upstream non deve passare per atteso.
    let expected = format!("{}/{}", UPSTREAM_HOST, UPSTREAM_REPO);
    for ok in [
        "https://github.com/openai/codex.git",
        "https://github.com/openai/codex",
        "git@github.com:openai/codex.git",
        "ssh://git@github.com/openai/codex.git",
    ] {
        let c = canonical_remote(ok).expect("URL legittimo non interpretato");
        assert!(
            c == expected,
            "remote legittimo non riconosciuto come atteso: {ok:?} -> {c:?} (atteso {expected:?})"
        );
    }
    // un remote che punta altrove (il nostro fork, un mirror, un repo vicino
    // ma non quello) NON e' upstream: il criterio lo distingue, non lo accetta
    // by host or name proximity.
    for wrong in [
        "https://github.com/DioNanos/codex-vl.git",
        "https://github.com/openai/codex-cli.git",
        "git@github.com:forks/codex-mirror.git",
    ] {
        let c = canonical_remote(wrong).expect("URL sbagliato interpretato");
        assert!(
            c != expected,
            "un remote sbagliato non deve passare per atteso: {wrong:?} -> {c:?} == {expected:?}"
        );
    }
    // un URL non interpretabile e' None: fail, non degrade silenzioso.
    assert!(
        canonical_remote("non-e-un-url").is_none(),
        "un URL non interpretabile deve dare None, non un canonical fittizio"
    );

    // https con PIU' di un '@' nell'autorita': None, non un canonical
    // fittizio. Questo URL viveva prima nella lista "honest" con la
    // giustificazione "l'host e' dopo l'ULTIMO '@'" — ma quella e' una
    // regola scritta a mano nel test, non il comportamento di Git. Misurato
    // (git credential fill, nessuna connessione: `git -c credential.helper=
    // -c 'credential.helper=!f(){ echo username=x; echo password=x; };f'
    // credential fill` con url=... in input) e confermato con `git
    // ls-remote` (it always fails, no sensitive data is at stake because
    // l'hostname e' rifiutato prima di qualunque tentativo di rete): Git
    // tratta il PRIMO '@' come separatore userinfo/host, non l'ultimo — per
    // "https://a@b@github.com/..." risolve host="b@github.com" (userinfo
    // "a"), non "github.com". "b@github.com" non e' un hostname valido:
    // curl rifiuta con "URL rejected: Bad hostname" prima di qualunque
    // connessione. Non esiste quindi un host DNS-risolvibile diverso da
    // quello atteso che Git contatterebbe con questo URL — ma il vecchio
    // parser lo dichiarava "atteso" (github.com) quando Git non ci sarebbe
    // MAI andato: la proprieta' che conta ("il parser vede lo stesso host
    // che contatterebbe Git") era violata anche se l'esito di sicurezza
    // pratico restava innocuo. Vedi il test
    // `canonical_remote_concorda_con_git_sullautorita` per la verifica
    // sistematica di questa proprieta' su tutti i casi qui sopra.
    assert!(
        canonical_remote("https://a@b@github.com/openai/codex.git").is_none(),
        "https con piu' di un '@' nell'autorita' deve dare None: Git tratta \
         il primo '@' come separatore, non l'ultimo, e il resto contenente \
         '@' non e' un hostname valido (misurato: Bad hostname, mai github.com)"
    );

    // CONTROLLO NEGATIVO — il gate che guardava e veniva ingannato. Un parser
    // permissivo in un confine di sicurezza fabbrica una prova falsa invece di
    // nessuna prova: scheme qualunque + '@' raccolto ovunque (rfind su tutta la
    // stringa, anche nel path) faceva canonizzare un URL locale come il repo
    // atteso, per cui sia la configurazione sia FETCH_HEAD passavano per
    // github.com/openai/codex e un commit vietato restava nascosto. Ora cio'
    // che non e' inequivocabilmente il repository atteso viene RIFIUTATO.
    //
    // (1) L'URL ESATTO dell'audit: scheme file + '@' nel path. Misurato prima
    // della correzione: canonizzava come github.com/openai/codex (== atteso).
    assert!(
        canonical_remote("file:///tmp/source@github.com/openai/codex.git").is_none(),
        "un URL file:// con '@' nel path non deve canonizzarsi come upstream: scheme non ammesso"
    );
    // (2) '@' nel path SENZA scheme file: la stessa idea, via forma scp-like.
    // Un prefisso con '/' prima del ':' non e' scp-like (il ':' e' nel path).
    // Misurato prima: canonizzava come github.com/openai/codex.
    assert!(
        canonical_remote("tmp/source@github.com:openai/codex").is_none(),
        "un input con '@' in un prefisso di path e ':' dopo non e' scp-like: deve dare None"
    );
    // (3) host che CONTIENE quello atteso come sottostringa: l'host e' preso
    // per intero e confrontato per intero (== / !=), non per sottostringa — un
    // lookalike non coincide con github.com/openai/codex.
    let lookalike = canonical_remote("https://github.com.altro.example/openai/codex.git");
    assert!(
        lookalike.as_deref() != Some(expected.as_str()),
        "un host lookalike (github.com.altro.example) non deve passare per github.com: {:?} == {expected:?}",
        lookalike
    );

    // L'identita' PUBBLICA del progetto NON e' un leak: non deve essere
    // flaggata. (dominio, mail e repo del fork sono dichiarati e pubblici.)
    for identity in ["dev@mmmbuto.com", "mmmbuto", "DioNanos/codex-vl"] {
        assert!(
            !has_isolated(identity, &handle),
            "l'identita' pubblica del progetto non e' un leak: {identity}"
        );
    }
}

// ---- CONTROLLO NEGATIVO: autorita' reale != attesa, l'URL ingannevole viene
// rifiutato comunque sia scritto. Pinna la proprieta' RFC 3986 che
// l'autenticazione del remote avrebbe dovuto chiudere ma non chiudeva:
// l'autorita' di un URL termina al primo di '/', '?' o '#' (RFC 3986 §3.2), e
// l' '@' di userinfo va cercato SOLO dentro l'autorita' cosi' delimitata.
// Delimitare solo sul '/' faceva canonizzare
// `https://127.0.0.1:9?@github.com/openai/codex.git` come
// `github.com/openai/codex` (l' '@' dopo '?' raccolto come userinfo): il gate
// si fidava di un remote che Git contatta a 127.0.0.1:9. Il discriminante non
// e' "il test fallisce" (classe1 e' gia' rosso di suo) ma il MOTIVO: un remote
// onesto e uno ingannevole producevano lo stesso panic (classe1, attribuzione
// AI), cioe' il gate si fidava di entrambi. Qui si verifica che il parser
// espone l'autorita' REALE — host diverso da github.com, o None — che e' il
// motivo per cui il gate di integrazione rifiuta invece di fidarsene.

/// Host di un canonical "host/owner/repo": la porzione prima del primo '/'.
fn canonical_host(c: &str) -> &str {
    c.split_once('/').map(|(h, _)| h).unwrap_or(c)
}

#[test]
fn url_ingannevole_autorita_reale_non_attesa_viene_rifiutato() {
    let expected = format!("{}/{}", UPSTREAM_HOST, UPSTREAM_REPO);

    // URL ingannevoli: l'autorita' reale NON e' github.com, ma l'URL e'
    // scritto per far sembrare che lo sia ( '@' nella query/fragment, host
    // atteso nel path, '@' con host finto prima di quello reale). Tutti
    // must be rejected as upstream, and the REASON must be visible:
    // l'host che il parser estrae non e' github.com.
    let deceptive: &[&str] = &[
        // '?@' : '@github.com' e' QUERY, l'autorita' reale e' 127.0.0.1:9.
        "https://127.0.0.1:9?@github.com/openai/codex.git",
        // '#@' : '@github.com' e' FRAGMENT, stessa idea via '#'.
        "https://127.0.0.1:9#@github.com/openai/codex.git",
        // '?' e '#' combinati.
        "https://127.0.0.1:9?#@github.com/openai/codex.git",
        "https://127.0.0.1:9#?@github.com/openai/codex.git",
        // '@' dopo '?' con un path reale prima della query: l'autorita' reale
        // 127.0.0.1 stays visible in the canonical form (an observable reason).
        "https://127.0.0.1:9/openai/codex?@github.com/openai/codex.git",
        // host atteso che compare nel PATH, non nell'autorita'.
        "https://evil.example.com/github.com/openai/codex.git",
        // confusione '@' classica: github.com come userinfo, host reale altrove.
        "https://github.com@evil.example/openai/codex.git",
    ];
    for url in deceptive {
        let got = canonical_remote(url);
        // Proprieta': non passa per il repo atteso.
        assert_ne!(
            got.as_deref(),
            Some(expected.as_str()),
            "URL ingannevole non deve passare per upstream atteso: {url:?} -> {got:?}"
        );
        // MOTIVO: l'host che il parser estrae (l'autorita' reale) non e'
        // github.com. Per None l'autorita' reale non lascia un path
        // interpretabile — comunque non github.com. Questo e' il punto: il
        // parser vede DENTRO l'URL, non si fida dell'apparenza.
        let host = got.as_deref().map(canonical_host);
        assert_ne!(
            host,
            Some(UPSTREAM_HOST),
            "il canonical deve mostrare l'autorita' reale, non l'host atteso: \
             {url:?} -> host {host:?}"
        );
    }

    // Una singola credenziale userinfo e URL onesti con query/fragment: NON
    // sono inganni. Una query/fragment dopo il path non cambia il repo. Il
    // gate must not over-restrict and reject an honest remote: a false
    // positivo costa una verifica umana, ma accusare l'innocente erode il
    // guardiano quanto fidarsi del colpevole.
    //
    // I quattro casi con ".git" PRIMA di query/fragment sono la forma
    // complete, not an extra case: a false positive found by the audit
    // (riprodotto: vedi il fix dello strip ".git" in canonical_remote) —
    // "https://github.com/openai/codex.git?foo=bar" veniva RIFIUTATO,
    // accused of pointing at a different repo ("...codex.git" != "...codex"),
    // mentre punta esattamente al repository atteso. Lo strip di ".git"
    // avveniva sull'URL grezzo intero, prima ancora di delimitare
    // l'autorita': con query o fragment in coda l'URL non finisce piu' per
    // ".git" and the strip had no effect. These cases had been removed from
    // test in una consegna precedente per evitare la combinazione invece di
    // correggere il parser — il test era stato piegato al difetto. Restano
    // qui nella forma completa.
    for honest in [
        "https://token@github.com/openai/codex.git",
        "https://github.com/openai/codex?foo=bar",
        "https://github.com/openai/codex#readme",
        "https://github.com/openai/codex.git?foo=bar",
        "https://github.com/openai/codex.git#readme",
        "https://github.com/openai/codex.git?foo=bar#readme",
    ] {
        let got = canonical_remote(honest).expect("URL onesto non interpretato");
        assert_eq!(
            got, expected,
            "URL onesto deve passare per atteso: {honest:?} -> {got:?} (atteso {expected:?})"
        );
    }
}

// ---- la proprieta' che conta: il parser vede lo stesso host di Git -------
//
// Non "canonical_remote e' conforme a RFC 3986" — quella e' un mezzo. La
// proprieta' e': quando canonical_remote() accetta un URL, l'host che
// estrae deve coincidere con l'host che GIT STESSO risolverebbe per quello
// stesso URL. Se canonical_remote rifiuta (None), va sempre bene: un
// rifiuto e' fail-closed per costruzione, non richiede che Git concordi
// sul rifiuto (Git potrebbe comunque "avere un'opinione" su un URL che il
// gate ha gia' scartato — non e' un problema, e' prudenza in piu').
//
// Questo test non inventa l'interpretazione di nessun URL: la chiede a Git
// (git_authority_for, sopra). E' rosso di suo se e solo se emerge una vera
// divergenza — non era mai successo finora nello sviluppo di questo file,
// ma la proprieta' era comunque non verificata: la conformita' RFC 3986
// was checked against an expectation written by hand in the test, never against
// Git.
#[test]
fn canonical_remote_concorda_con_git_sullautorita() {
    let expected_host = UPSTREAM_HOST;

    // Ogni URL gia' esercitato altrove in questo file dai test sopra, piu'
    // il caso rifiutato per la divergenza trovata scrivendo QUESTO test
    // (vedi sotto): l'insieme e' lo stesso, la domanda e' diversa — non
    // "canonical_remote da' l'esito che il test si aspetta" ma "quando
    // canonical_remote accetta, Git concorda sull'host".
    let urls: &[&str] = &[
        // legittimi (tutte le forme)
        "https://github.com/openai/codex.git",
        "https://github.com/openai/codex",
        "git@github.com:openai/codex.git",
        "ssh://git@github.com/openai/codex.git",
        // sbagliati ma interpretabili (host reale, diverso da quello atteso)
        "https://github.com/DioNanos/codex-vl.git",
        "https://github.com/openai/codex-cli.git",
        "git@github.com:forks/codex-mirror.git",
        // non interpretabile
        "non-e-un-url",
        // rifiutati per scheme non ammesso o forma non scp-like
        "file:///tmp/source@github.com/openai/codex.git",
        "tmp/source@github.com:openai/codex",
        // lookalike host (sottostringa, non identita')
        "https://github.com.altro.example/openai/codex.git",
        // RFC 3986: autorita' delimitata da '/','?','#', '@' cercato solo
        // dentro l'autorita' cosi' delimitata
        "https://127.0.0.1:9?@github.com/openai/codex.git",
        "https://127.0.0.1:9#@github.com/openai/codex.git",
        "https://127.0.0.1:9?#@github.com/openai/codex.git",
        "https://127.0.0.1:9#?@github.com/openai/codex.git",
        "https://127.0.0.1:9/openai/codex?@github.com/openai/codex.git",
        "https://evil.example.com/github.com/openai/codex.git",
        "https://github.com@evil.example/openai/codex.git",
        // onesti con credenziale singola o query/fragment
        "https://token@github.com/openai/codex.git",
        "https://github.com/openai/codex?foo=bar",
        "https://github.com/openai/codex#readme",
        // divergenza REALE trovata dall'audit e riprodotta: lo strip di
        // ".git" operava sull'URL grezzo intero, non sul path canonico —
        // con query/fragment in coda ".git" restava nel path e questi URL
        // (perfettamente onesti: Git contatta ESATTAMENTE
        // github.com/openai/codex) venivano rifiutati, accusati di puntare
        // a un repo diverso. Qui e' il primo caso in cui parser e Git
        // divergevano davvero — non un'ipotesi caduta alla misura come il
        // backslash case, a real false positive. See the strip fix
        // ".git" in canonical_remote.
        "https://github.com/openai/codex.git?foo=bar",
        "https://github.com/openai/codex.git#readme",
        "https://github.com/openai/codex.git?foo=bar#readme",
        // divergenza trovata scrivendo questo test (vedi sotto per la misura
        // e il fix): https con PIU' di un '@' nell'autorita'.
        "https://a@b@github.com/openai/codex.git",
    ];

    let mut checked = 0usize;
    let mut no_git_opinion = Vec::new();
    for url in urls {
        let parser_host = canonical_remote(url).map(|c| canonical_host(&c).to_string());
        let Some(parser_host) = parser_host else {
            // Rifiuto: sempre sicuro, non richiede concordanza da Git.
            continue;
        };
        match git_authority_for(url) {
            Some(git_host) => {
                checked += 1;
                assert_eq!(
                    parser_host, git_host,
                    "canonical_remote accetta {url:?} come host {parser_host:?}, \
                     ma Git risolverebbe {git_host:?}: il parser non vede lo \
                     stesso host che contatterebbe Git"
                );
            }
            None => no_git_opinion.push(*url),
        }
    }
    assert!(
        no_git_opinion.is_empty(),
        "canonical_remote accetta un URL su cui Git non ha nemmeno un'opinione \
         interrogabile (nessun oggetto da confrontare, non una concordanza): {no_git_opinion:?}"
    );
    assert!(
        checked >= 10,
        "il test deve aver confrontato un numero sostanziale di URL con Git, \
         non solo aver attraversato rifiuti: controllati {checked}"
    );

    // Il caso che sopra e' nella lista ma per costruzione (canonical_remote
    // rifiuta) non entra nel confronto host-per-host: verificarlo
    // esplicitamente e' il punto di questo test. MISURA (nessuna
    // connessione: git credential fill con helper azzerato; confermato con
    // git ls-remote reale, che fallisce sempre e non scambia mai dati
    // sensibili perche' l'hostname e' rifiutato prima di qualunque
    // connessione): per "https://a@b@github.com/openai/codex.git" Git
    // risolve host="b@github.com" (userinfo "a", separatore = PRIMO '@',
    // non l'ultimo) — un hostname che CONTIENE '@' e che curl rifiuta con
    // "URL rejected: Bad hostname" prima di qualunque tentativo di rete.
    // canonical_remote rifiuta (None): corretto, perche' Git non
    // contatterebbe MAI un host DNS-risolvibile per questo URL — ma il
    // vecchio parser (rfind, ultimo '@') leggeva "github.com" qui, una
    // proprieta' falsa anche se innocua in pratica (nessun host malevolo
    // realmente raggiungibile: qualunque autorita' https con 2+ '@' produce
    // sempre, dopo il primo '@', un resto che CONTIENE '@' e viene sempre
    // rifiutato da curl come hostname malformato — verificato anche con 3
    // '@' consecutivi).
    let deceptive_multi_at = "https://a@b@github.com/openai/codex.git";
    assert!(
        canonical_remote(deceptive_multi_at).is_none(),
        "https con piu' di un '@' deve restare rifiutato"
    );
    match git_authority_for(deceptive_multi_at) {
        Some(git_host) => assert_ne!(
            strip_port(&git_host),
            expected_host,
            "se Git avesse un'opinione su questo URL, non deve MAI essere \
             l'host atteso (altrimenti rifiutarlo sarebbe un falso negativo, \
             non prudenza): {git_host:?}"
        ),
        None => {
            // Anche se in questa esecuzione git_authority_for non riesce a
            // interrogare Git (es. `git credential fill` fallisse per un
            // motivo ambientale), il rifiuto di canonical_remote resta
            // corretto e verificato sopra: non e' un requisito che questo
            // ramo produca Some per essere una consegna valida.
        }
    }

    // Secondo giro sullo stesso test, stesso principio ("chiedi a Git, non
    // ricostruire"): un primo tentativo aveva reso l'oracolo case-
    // insensitive sullo scheme, misurando SOLO `git credential fill`
    // (che risponde a "HTTPS://..." con host=github.com). Verificato
    // *anche* il vero trasporto (nessuna rete: fallisce PRIMA di ogni I/O
    // in entrambi i casi): `git ls-remote 'HTTPS://127.0.0.1:1/x'` -> "git:
    // 'remote-HTTPS' is not a git command"; con lo scheme minuscolo verso
    // lo stesso indirizzo, Git TENTA davvero la connessione ("Failed to
    // connect"). Il credential subsystem e il dispatch del trasporto sono
    // due sotto-sistemi DIVERSI di Git e qui non concordano: "HTTPS://..."
    // non produce MAI un fetch riuscito, qualunque cosa dica il
    // credential lookup. La proprieta' che conta e' "l'host che Git
    // contatterebbe per un fetch reale" — quindi lo scheme resta
    // case-sensitive, ed e' canonical_remote che e' stato corretto per
    // allinearsi (era lui il permissivo di troppo, non l'oracolo).
    for mismatched_case in [
        "HTTPS://github.com/openai/codex.git",
        "SSH://git@github.com/openai/codex.git",
    ] {
        assert!(
            canonical_remote(mismatched_case).is_none(),
            "uno scheme con case diverso da \"https\"/\"ssh\" non produce mai un \
             fetch riuscito (Git cerca un remote helper esterno case-preservato \
             che non esiste): {mismatched_case:?} deve restare rifiutato"
        );
        // L'oracolo deve concordare sul rifiuto: nessuna opinione
        // utilizzabile, non "nessun oggetto da confrontare per un bug
        // dell'oracolo" — la distinzione che questo intero test esiste per
        // fare. Qui il None e' quello giusto: sia canonical_remote sia
        // git_authority_for lo dicono per lo STESSO motivo (lo scheme non
        // e' quello che Git dispatcha), non per due motivi diversi.
        assert!(
            git_authority_for(mismatched_case).is_none(),
            "l'oracolo deve concordare che Git non ha un'opinione utilizzabile \
             per {mismatched_case:?} (nessun trasporto la riconoscerebbe)"
        );
    }
}

// ---- CONTROLLO NEGATIVO: un binario inatteso FA FALLIRE, non e' saltato ----

#[test]
fn un_binario_inatteso_in_testo_fa_fallire_non_essere_saltato() {
    // Un binario non dichiarato NON deve
    // essere saltato in silenzio. Un NUL in un file di testo atteso produce
    // una colpa "binario da ispezionare", mai verde.
    let v = vec![Vietato {
        needle: op_handle(),
        perche: "handle operatore (di prova)",
        ci: false,
    }];
    let f = scan_text("src/fittizio.dat", b"before\x00after", &v, true);
    assert!(
        !f.is_empty(),
        "un binario (NUL) in un file di testo atteso deve essere colpevole, non saltato"
    );
    assert!(
        f.iter()
            .any(|s| s.contains("binario") && s.contains("ispezionare")),
        "segnalato come binario da ispezionare: {f:?}"
    );
    // Anche se contiene il needle: il gate NON lo nasconde nel verde —
    // restituisce la colpa binaria (ispezionare), non la salta.
    let g = scan_text("src/fittizio.rs", b"x\x00y", &v, true);
    assert!(
        g.iter().any(|s| s.contains("binario")),
        "il NUL prevale: ispezionare, non verde: {g:?}"
    );
}

// ---- CONTROLLO NEGATIVO: ref stale + URL corretto => il gate CADE ---------

/// Rimuove directory scratch alla fine del test (anche su panic): il fixture
/// e' completamente autocontenuto, il repo reale non viene toccato e nessuno
/// state is left behind ("disable and restore in the same command").
struct Scratch {
    dirs: Vec<PathBuf>,
}
impl Scratch {
    fn new(dirs: Vec<PathBuf>) -> Self {
        Scratch { dirs }
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        for d in &self.dirs {
            let _ = fs::remove_dir_all(d);
        }
    }
}

/// Literal that replaces any URL this gate cannot sanitize: the raw string
/// is never reported, it may carry credentials.
const UNPARSEABLE_URL: &str = "<unparseable-url>";

/// Literal that replaces any fetch refspec value that does not match the strict
/// `(+)?refs/...:refs/...` shape: an unvalidated `.fetch` value must never leak.
const INVALID_REFSPEC: &str = "<invalid-refspec>";

fn is_valid_host(host: &str) -> bool {
    if host.starts_with('[') {
        let Some((addr, suffix)) = host.strip_prefix('[').and_then(|s| s.split_once(']')) else {
            return false;
        };
        if addr.is_empty()
            || !addr
                .bytes()
                .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
        {
            return false;
        }
        return suffix.strip_prefix(':').map_or(suffix.is_empty(), |port| {
            !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit())
        });
    }
    let hostname = if let Some((h, port)) = host.split_once(':') {
        if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        h
    } else {
        host
    };
    !hostname.is_empty()
        && !hostname.starts_with('.')
        && !hostname.ends_with('.')
        && !hostname.contains("..")
        && hostname
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
}

/// Strips userinfo, query and fragment from a URL using only `std`. Host and
/// path stay (needed to tell remotes apart); anything this minimal parser
/// cannot handle — including spaces, control characters, quotes, backslashes,
/// `?`/`#` in authority, scp-like forms or malformed authorities — becomes the
/// literal `<unparseable-url>`: the raw string is never returned.
fn sanitize_url(raw: &str) -> String {
    if raw.is_empty()
        || raw
            .bytes()
            .any(|b| b <= 0x20 || b == 0x7f || matches!(b, b'\'' | b'"' | b'\\'))
    {
        return UNPARSEABLE_URL.to_string();
    }
    let Some((scheme, rest)) = raw.split_once("://") else {
        return UNPARSEABLE_URL.to_string();
    };
    let mut scheme_chars = scheme.chars();
    let scheme_ok = matches!(scheme_chars.next(), Some(c) if c.is_ascii_alphabetic())
        && scheme_chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    if !scheme_ok {
        return UNPARSEABLE_URL.to_string();
    }
    // The authority ends at the first '/' with the query and fragment still
    // in place: cutting on '?'/'#' up front would leak userinfo that
    // contains them, and an authority that still carries one is ambiguous.
    let (authority, raw_path) = rest.split_once('/').unwrap_or((rest, ""));
    if authority.contains('?') || authority.contains('#') {
        return UNPARSEABLE_URL.to_string();
    }
    // Userinfo is everything up to the LAST '@' of the authority.
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |parts| parts.1);
    // Only the path is cut on the first query or fragment separator.
    let path = raw_path.split(['?', '#']).next().unwrap_or("");
    if scheme == "file" {
        if path.is_empty() || (!host.is_empty() && !is_valid_host(host)) {
            return UNPARSEABLE_URL.to_string();
        }
    } else if !is_valid_host(host) {
        return UNPARSEABLE_URL.to_string();
    }
    if path.is_empty() {
        return format!("{scheme}://{host}");
    }
    format!("{scheme}://{host}/{path}")
}

fn matches_exact_dir(candidate_path: &str, dir: &Path) -> bool {
    if candidate_path == dir.display().to_string() {
        return true;
    }
    fs::canonicalize(dir)
        .ok()
        .is_some_and(|canon| candidate_path == canon.display().to_string())
}

fn path_under_dir(candidate_path: &str, dir: &Path) -> bool {
    fn under_str(candidate: &str, base: &str) -> bool {
        candidate == base
            || candidate
                .strip_prefix(base)
                .is_some_and(|tail| tail.starts_with('/'))
    }
    if under_str(candidate_path, &dir.display().to_string()) {
        return true;
    }
    fs::canonicalize(dir)
        .ok()
        .is_some_and(|canon| under_str(candidate_path, &canon.display().to_string()))
}

fn format_known_url(raw: &str, repo: Option<&Path>, upstream: Option<&Path>) -> String {
    let sanitized = sanitize_url(raw);
    if sanitized == UNPARSEABLE_URL {
        return sanitized;
    }
    if let Some(file_path) = sanitized.strip_prefix("file://") {
        if upstream.is_some_and(|u| matches_exact_dir(file_path, u)) {
            return "file://<upstream>".to_string();
        }
        if repo.is_some_and(|r| matches_exact_dir(file_path, r)) {
            return "file://<repo>".to_string();
        }
    }
    sanitized
}

fn is_valid_oid(s: &str) -> bool {
    (4..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_valid_ref_token(s: &str, allow_star: bool) -> bool {
    if s.is_empty()
        || s.starts_with('/')
        || s.ends_with('/')
        || s.contains("//")
        || s.contains("..")
        || s.starts_with('.')
        || s.ends_with('.')
        || s.contains("/.")
        || s.ends_with(".lock")
    {
        return false;
    }
    s.bytes().all(|b| {
        b.is_ascii_alphanumeric()
            || matches!(b, b'/' | b'-' | b'_' | b'.')
            || (allow_star && b == b'*')
    })
}

fn sanitize_fetch_refspec(raw: &str) -> String {
    let trimmed = raw.trim();
    let body = trimmed.strip_prefix('+').unwrap_or(trimmed);
    let Some((src, dst)) = body.split_once(':') else {
        return INVALID_REFSPEC.to_string();
    };
    if dst.contains(':') {
        return INVALID_REFSPEC.to_string();
    }
    let src_ok = src
        .strip_prefix("refs/")
        .is_some_and(|rest| !rest.is_empty())
        && is_valid_ref_token(src, true);
    let dst_ok = dst
        .strip_prefix("refs/")
        .is_some_and(|rest| !rest.is_empty())
        && is_valid_ref_token(dst, true);
    if src_ok && dst_ok {
        trimmed.to_string()
    } else {
        INVALID_REFSPEC.to_string()
    }
}

fn parse_fetch_ref_line(trimmed: &str) -> Option<String> {
    let (flag, rest) = match trimmed.split_once(char::is_whitespace) {
        Some((first, tail)) if matches!(first, "*" | "=" | "+" | "-" | "t" | "!") => {
            (Some(first), tail.trim_start())
        }
        _ => (None, trimmed),
    };
    let (status_tok, after_status) = if let Some(inner_and_rest) = rest.strip_prefix('[') {
        let (label, tail) = inner_and_rest.split_once(']')?;
        let allowed_label = matches!(
            label,
            "new branch"
                | "new tag"
                | "new ref"
                | "up to date"
                | "deleted"
                | "tag update"
                | "rejected"
        );
        if !allowed_label {
            return None;
        }
        (format!("[{label}]"), tail.trim_start())
    } else {
        let (range_tok, tail) = rest.split_once(char::is_whitespace)?;
        let (old_oid, new_oid) = range_tok
            .split_once("...")
            .or_else(|| range_tok.split_once(".."))?;
        if !is_valid_oid(old_oid) || !is_valid_oid(new_oid) {
            return None;
        }
        (range_tok.to_string(), tail.trim_start())
    };
    let mut parts = after_status.split_whitespace();
    let src = parts.next()?;
    let arrow = parts.next()?;
    let dst = parts.next()?;
    if arrow != "->" {
        return None;
    }
    let src_ok = (status_tok == "[deleted]" && src == "(none)") || is_valid_ref_token(src, false);
    let dst_ok = is_valid_ref_token(dst, false);
    if !src_ok || !dst_ok {
        return None;
    }
    let note = match (parts.next(), parts.next(), parts.next()) {
        (None, _, _) => "",
        (Some("(forced"), Some("update)"), None) => " (forced update)",
        (Some("(non-fast-forward)"), None, _) => " (non-fast-forward)",
        _ => return None,
    };
    let flag_prefix = flag.map_or(String::new(), |f| format!("{f} "));
    Some(format!("{flag_prefix}{status_tok} {src} -> {dst}{note}"))
}

fn push_omitted(out_lines: &mut Vec<String>, omitted: &mut usize) {
    if *omitted > 0 {
        let count = *omitted;
        out_lines.push(format!("<{count} lines omitted>"));
        *omitted = 0;
    }
}

fn format_allow_listed_lines(
    text: &str,
    mut parse_line: impl FnMut(&str) -> Option<String>,
) -> Vec<String> {
    let mut out_lines: Vec<String> = Vec::new();
    let mut omitted: usize = 0;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(formatted) = parse_line(trimmed) {
            push_omitted(&mut out_lines, &mut omitted);
            out_lines.push(formatted);
        } else {
            omitted += 1;
        }
    }
    push_omitted(&mut out_lines, &mut omitted);
    out_lines
}

/// Allow-listed formatter for captured `git fetch -v` output: reconstructs only
/// recognized `From <url>` and ref-update lines from validated fields, replacing
/// every unrecognized line with a bounded `<N lines omitted>` counter.
fn sanitize_fetch_output_stream(
    text: &str,
    repo: Option<&Path>,
    upstream: Option<&Path>,
) -> String {
    let out_lines = format_allow_listed_lines(text, |trimmed| {
        if let Some(url_raw) = trimmed.strip_prefix("From ") {
            let safe_url = format_known_url(url_raw.trim(), repo, upstream);
            return Some(format!("From {safe_url}"));
        }
        parse_fetch_ref_line(trimmed)
    });
    if out_lines.is_empty() {
        "<empty>".to_string()
    } else {
        out_lines.join("\n")
    }
}

fn sanitize_git_version_output(text: &str) -> String {
    format_allow_listed_lines(text, |trimmed| {
        if trimmed.starts_with("git version ")
            && trimmed.bytes().all(|b| {
                b.is_ascii_alphanumeric() || matches!(b, b' ' | b'.' | b'-' | b'_' | b'(' | b')')
            })
        {
            Some(trimmed.to_string())
        } else {
            None
        }
    })
    .join("\n")
}

fn sanitize_for_each_ref_output(text: &str) -> String {
    format_allow_listed_lines(text, |trimmed| {
        let mut parts = trimmed.split_whitespace();
        match (parts.next(), parts.next(), parts.next()) {
            (Some(refname), Some(oid), None)
                if is_valid_ref_token(refname, false) && is_valid_oid(oid) =>
            {
                Some(format!("{refname} {oid}"))
            }
            _ => None,
        }
    })
    .join("\n")
}

fn sanitize_ls_remote_output(text: &str) -> String {
    format_allow_listed_lines(text, |trimmed| {
        let mut parts = trimmed.split_whitespace();
        match (parts.next(), parts.next(), parts.next()) {
            (Some(oid), Some(refname), None)
                if is_valid_oid(oid)
                    && (refname == "HEAD" || is_valid_ref_token(refname, false)) =>
            {
                Some(format!("{oid}\t{refname}"))
            }
            _ => None,
        }
    })
    .join("\n")
}

fn sanitize_fetch_refspec_lines(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        lines.push(sanitize_fetch_refspec(trimmed));
    }
    lines.join("\n")
}

fn sanitize_upstream_config_origins(
    text: &str,
    repo: Option<&Path>,
    upstream: Option<&Path>,
) -> String {
    let mut origin_lines: Vec<String> = Vec::new();
    for line in text.lines() {
        // `--show-origin` separates the origin from the rest with a tab, and
        // the origin itself may contain spaces ("command line:"). Discard any
        // unexpected key, unexpected origin format, or malformed line.
        let Some((origin, remainder)) = line.split_once('\t') else {
            continue;
        };
        let Some((key, value)) = remainder.split_once(' ') else {
            continue;
        };
        let value = value.trim();
        if origin.is_empty() || key.is_empty() || value.is_empty() {
            continue;
        }
        if !matches!(key, "remote.upstream.url" | "remote.upstream.fetch") {
            continue;
        }
        let origin_label = if origin == "command line:" {
            "command-line"
        } else if let Some(path) = origin.strip_prefix("file:") {
            if repo.is_some_and(|r| path_under_dir(path, r)) {
                "repo"
            } else if upstream.is_some_and(|u| path_under_dir(path, u)) {
                "upstream"
            } else if path.starts_with("/etc/") || path.contains("/etc/gitconfig") {
                "system"
            } else if path.ends_with("/.gitconfig") || path.contains("/.config/git/") {
                "global"
            } else {
                continue;
            }
        } else {
            continue;
        };
        let safe_value = if key == "remote.upstream.url" {
            format_known_url(value, repo, upstream)
        } else {
            sanitize_fetch_refspec(value)
        };
        origin_lines.push(format!("{origin_label} {key} {safe_value}"));
    }
    origin_lines.join("\n")
}

// Pure unit test of the URL sanitizer: fake, recognizable values only, no real
// names, no external process.
#[test]
fn sanitize_url_keeps_only_allow_listed_parts() {
    // userinfo stripped, host and path kept
    assert_eq!(
        sanitize_url("https://fake-user:fake-token@example.invalid/org/repo.git"),
        "https://example.invalid/org/repo.git"
    );
    // query and fragment stripped
    assert_eq!(
        sanitize_url("https://example.invalid/org/repo.git?k=v#frag"),
        "https://example.invalid/org/repo.git"
    );
    // file:// keeps its path (empty host is valid there)
    assert_eq!(
        sanitize_url("file:///fake/tmp/up.git"),
        "file:///fake/tmp/up.git"
    );
    // no path: nothing is appended
    assert_eq!(
        sanitize_url("https://example.invalid"),
        "https://example.invalid"
    );
    // userinfo without a path: stripped, no separator added
    assert_eq!(
        sanitize_url("https://fake-user@example.invalid"),
        "https://example.invalid"
    );
    // '@' in the path is not userinfo: the authority ends at the first '/'
    assert_eq!(
        sanitize_url("https://example.invalid/org/fake@name.git"),
        "https://example.invalid/org/fake@name.git"
    );
    // the port survives with the userinfo stripped
    assert_eq!(
        sanitize_url("https://fake-user@example.invalid:8443/org/repo.git"),
        "https://example.invalid:8443/org/repo.git"
    );
    // bracketed IPv6 host with port survives with userinfo stripped
    assert_eq!(
        sanitize_url("https://fake-user@[::1]:8443/org/repo.git"),
        "https://[::1]:8443/org/repo.git"
    );
    // userinfo holding '#' or '?': the authority is ambiguous, fail closed
    assert_eq!(
        sanitize_url("https://user:p#ss@host.invalid/x"),
        "<unparseable-url>"
    );
    assert_eq!(
        sanitize_url("https://user:p?ss@host.invalid/x"),
        "<unparseable-url>"
    );
    // a query before any path makes the authority ambiguous too
    assert_eq!(
        sanitize_url("https://host.invalid?x=1"),
        "<unparseable-url>"
    );
    // query and fragment are cut from the path only
    assert_eq!(
        sanitize_url("https://host.invalid/p?x=1#f"),
        "https://host.invalid/p"
    );
    // the fragment cut removes a later '@' as well
    assert_eq!(
        sanitize_url("https://u:p@host.invalid/a#b@c"),
        "https://host.invalid/a"
    );
    // scp-like form: outside this minimal parser, never the raw string
    assert_eq!(
        sanitize_url("fake@host.invalid:org/repo"),
        "<unparseable-url>"
    );
    // quotes, whitespace and control characters fail closed
    for raw in [
        "'https://fake-user:FAKE_TOKEN@example.invalid/repo'",
        "\"https://fake-user:FAKE_TOKEN@example.invalid/repo\"",
        "https://fake-user:FAKE_A FAKE_B@example.invalid/repo",
        "https://fake-user@example.invalid/repo\tpart",
        "https://fake-user@example.invalid/repo\npart",
        "https://fake-user@example.invalid/repo\rpart",
        "https://fake-user@example.invalid/repo\0part",
    ] {
        let out = sanitize_url(raw);
        assert_eq!(out, "<unparseable-url>");
        assert!(!out.contains("fake-user"));
        assert!(!out.contains("FAKE_"));
    }
    // malformed authorities fail closed
    for raw in [
        "",
        "https://",
        "https:///org/repo",
        "https://fake-user@/org/repo",
        "https://:8443/org/repo",
        "https://example.invalid:/org/repo",
        "https://example.invalid:bad/org/repo",
        "https://example.invalid:80:90/org/repo",
        "https://fake-user@[::1/org/repo",
        "file://",
    ] {
        assert_eq!(sanitize_url(raw), "<unparseable-url>", "input: {raw}");
    }
}

// Pure unit tests for stream/config diagnostics: no free text and no
// unvalidated config values leak into report lines.
#[test]
fn fetch_output_and_config_sanitizers_drop_unrecognized_values() {
    // Unrecognized free text — including quoted URLs with spaces — is never echoed.
    let quoted_err = "fatal: 'https://fake-user:FAKE_A FAKE_B@example.invalid/repo'";
    let out_err = sanitize_fetch_output_stream(quoted_err, None, None);
    assert_eq!(out_err, "<1 lines omitted>");
    assert!(!out_err.contains("FAKE_"));
    assert!(!out_err.contains("fake-user"));

    // Arbitrary warning + `From` line that fails to parse + recognized ref update lines.
    let stream = concat!(
        "From https://fake-user:FAKE_TOKEN@example.invalid/org/repo\n",
        " * [new branch]      main       -> upstream/main\n",
        "warning: arbitrary message https://fake-user:FAKE_X@example.invalid\n",
        "   0123456..89abcdef  main       -> upstream/main\n",
        " + 0123456...89abcdef main      -> upstream/main  (forced update)\n",
        " * [new branch] main -> upstream/main FAKE_TRAILER\n",
    );
    let out_stream = sanitize_fetch_output_stream(stream, None, None);
    assert_eq!(
        out_stream,
        concat!(
            "From https://example.invalid/org/repo\n",
            "* [new branch] main -> upstream/main\n",
            "<1 lines omitted>\n",
            "0123456..89abcdef main -> upstream/main\n",
            "+ 0123456...89abcdef main -> upstream/main (forced update)\n",
            "<1 lines omitted>",
        )
    );
    assert!(!out_stream.contains("FAKE_"));
    assert!(!out_stream.contains("fake-user"));

    // Fetch refspec validator allows only valid refspecs and rejects fake URLs.
    assert_eq!(
        sanitize_fetch_refspec("+refs/heads/*:refs/remotes/upstream/*"),
        "+refs/heads/*:refs/remotes/upstream/*"
    );
    assert_eq!(
        sanitize_fetch_refspec("refs/heads/main:refs/remotes/upstream/main"),
        "refs/heads/main:refs/remotes/upstream/main"
    );
    for bad in [
        "https://fake-user:FAKE_TOKEN@example.invalid/repo",
        "+refs/heads/*",
        ":refs/remotes/upstream/main",
        "refs/heads/main:refs/remotes/upstream/main:extra",
        "heads/main:refs/remotes/upstream/main",
        "",
    ] {
        let out = sanitize_fetch_refspec(bad);
        assert_eq!(out, "<invalid-refspec>");
        assert!(!out.contains("FAKE_"));
        assert!(!out.contains("fake-user"));
    }

    // Config origins keep only `remote.upstream.{url,fetch}` from recognized origins.
    let fake_repo = Path::new("/fake/tmp/repo");
    let fake_up = Path::new("/fake/tmp/up.git");
    let origins = concat!(
        "command line:\tremote.probe.fetch https://fake-user:FAKE_TOKEN@example.invalid/repo\n",
        "command line:\tremote.upstream.fetch https://fake-user:FAKE_TOKEN@example.invalid/repo\n",
        "command line:\tremote.upstream.url https://fake-user:FAKE_TOKEN@example.invalid/repo\n",
        "file:/fake/tmp/repo/.git/config\tremote.upstream.fetch +refs/heads/*:refs/remotes/upstream/*\n",
        "file:/fake/tmp/repo/.git/config\tremote.upstream.url file:///fake/tmp/up.git\n",
        "blob:deadbeef\tremote.upstream.url https://fake-user@example.invalid/repo\n",
        "malformed-line-without-tab remote.upstream.url https://example.invalid/repo\n",
    );
    let out_origins = sanitize_upstream_config_origins(origins, Some(fake_repo), Some(fake_up));
    assert_eq!(
        out_origins,
        concat!(
            "command-line remote.upstream.fetch <invalid-refspec>\n",
            "command-line remote.upstream.url https://example.invalid/repo\n",
            "repo remote.upstream.fetch +refs/heads/*:refs/remotes/upstream/*\n",
            "repo remote.upstream.url file://<upstream>",
        )
    );
    assert!(!out_origins.contains("FAKE_"));
    assert!(!out_origins.contains("fake-user"));
    assert!(!out_origins.contains("remote.probe.fetch"));
    assert!(!out_origins.contains("/fake/tmp"));
}

/// `git fetch -v upstream` with the output captured instead of `-q`: on some
/// git versions the fetch exits 0 without creating refs/remotes/upstream, and
/// a quiet fetch hides why. Still aborts the test when the fetch itself
/// fails, emitting only status and allow-listed structured lines.
fn fetch_upstream_verbose(root: &Path) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["fetch", "-v", "upstream"])
        .output()
        .expect("git fetch runnable");
    let stdout_text = String::from_utf8_lossy(&out.stdout);
    let stderr_text = String::from_utf8_lossy(&out.stderr);
    let status = out.status;
    let safe_stdout = sanitize_fetch_output_stream(&stdout_text, Some(root), None);
    let safe_stderr = sanitize_fetch_output_stream(&stderr_text, Some(root), None);
    let report = format!(
        "$ git -C <repo> fetch -v upstream\nstatus: {status}\nstdout:\n{safe_stdout}\nstderr:\n{safe_stderr}"
    );
    assert!(
        out.status.success(),
        "git fetch -v upstream failed:\n{report}"
    );
    report
}

/// Failure-only diagnostics for the local fetch fixtures, restricted to
/// allow-listed non-sensitive fields: git version, validated ref names and
/// oids, the exit status of every command, validated upstream fetch refspec,
/// sanitized/symbolic upstream URL and symbolic origins of the upstream remote
/// config. Raw command output, unvalidated values and arbitrary environment
/// data never enter the report. Every section is best-effort: this must never
/// change a test outcome.
fn fetch_diagnostics(repo: &Path, upstream: &Path) -> String {
    /// One best-effort `git` run: the report shows label and exit status,
    /// stdout stays with the caller so only allow-listed fields are shown.
    struct GitOut {
        label: String,
        status: String,
        stdout: String,
    }
    fn run(dir: Option<&str>, root: Option<&Path>, args: &[&str]) -> GitOut {
        let mut cmd = Command::new("git");
        if let Some(root) = root {
            cmd.arg("-C").arg(root);
        }
        let dir_prefix = dir.map(|d| format!("-C {d} ")).unwrap_or_default();
        let joined_args = args.join(" ");
        let label = format!("$ git {dir_prefix}{joined_args}");
        match cmd.args(args).output() {
            Ok(o) => GitOut {
                label,
                status: o.status.to_string(),
                stdout: String::from_utf8_lossy(&o.stdout).to_string(),
            },
            Err(e) => GitOut {
                label,
                status: format!("not runnable: {e}"),
                stdout: String::new(),
            },
        }
    }
    fn section(out: &GitOut, body: &str) -> String {
        let label = &out.label;
        let status = &out.status;
        if body.is_empty() {
            format!("{label}\nstatus: {status}")
        } else {
            format!("{label}\nstatus: {status}\n{body}")
        }
    }
    let mut sections: Vec<String> = Vec::new();

    // Git version: allow-listed shape only.
    let version = run(None, None, &["--version"]);
    let version_body = sanitize_git_version_output(&version.stdout);
    sections.push(section(&version, &version_body));

    // Ref names and oids only: every line is re-validated structurally.
    let refs_repo = run(
        Some("<repo>"),
        Some(repo),
        &["for-each-ref", "--format=%(refname) %(objectname)", "refs/"],
    );
    let refs_repo_body = sanitize_for_each_ref_output(&refs_repo.stdout);
    sections.push(section(&refs_repo, &refs_repo_body));
    let refs_upstream = run(
        Some("<upstream>"),
        Some(upstream),
        &["for-each-ref", "--format=%(refname) %(objectname)", "refs/"],
    );
    let refs_upstream_body = sanitize_for_each_ref_output(&refs_upstream.stdout);
    sections.push(section(&refs_upstream, &refs_upstream_body));

    // ls-remote of the upstream remote: exit status plus validated oid/ref pairs.
    let ls_remote = run(Some("<repo>"), Some(repo), &["ls-remote", "upstream"]);
    let ls_remote_body = sanitize_ls_remote_output(&ls_remote.stdout);
    sections.push(section(&ls_remote, &ls_remote_body));

    // Fetch refspec of the upstream remote: validated against strict refspec shape.
    let refspec = run(
        Some("<repo>"),
        Some(repo),
        &["config", "--get", "remote.upstream.fetch"],
    );
    let refspec_body = sanitize_fetch_refspec_lines(&refspec.stdout);
    sections.push(section(&refspec, &refspec_body));

    // Upstream URL: symbolic when matching known test paths, otherwise sanitized.
    let url = run(
        Some("<repo>"),
        Some(repo),
        &["remote", "get-url", "upstream"],
    );
    let trimmed_url = url.stdout.trim();
    let url_body = if trimmed_url.is_empty() {
        String::new()
    } else {
        format_known_url(trimmed_url, Some(repo), Some(upstream))
    };
    sections.push(section(&url, &url_body));

    // Origins of `remote.upstream.{url,fetch}` only, mapped to symbolic labels.
    let origins = run(
        Some("<repo>"),
        Some(repo),
        &[
            "config",
            "--show-origin",
            "--get-regexp",
            "^remote\\.upstream\\.(url|fetch)$",
        ],
    );
    let origins_body =
        sanitize_upstream_config_origins(&origins.stdout, Some(repo), Some(upstream));
    sections.push(section(&origins, &origins_body));

    sections.join("\n----\n")
}

#[test]
fn ref_stale_con_url_corretto_cade_invece_di_dare_zero_colpe() {
    // Caso misurato: ref stale (scaricati da un remote diverso) + URL corretto
    // (`git remote set-url` a openai/codex SENZA re-fetch). Senza il controllo
    // di provenienza il gate seleziona 1 commit, trova 0 colpe e VERDE: il
    // commit vietato resta nascosto (raggiungibile dal ref stale => classificato
    // "upstream" => non ispezionato). Con il controllo di provenienza il gate
    // CADE dicendo che i ref non sono provati. Rete: NESSUNA — i remote sono
    // file:// locali e l'URL corretto non viene mai fetchato; un gate che
    // facesse lui il fetch dipenderebbe dalla rete e cadrebbe a caso.

    let pid = std::process::id();
    let tmp = std::env::temp_dir().join(format!("fork-gate-stale-{pid}"));
    let wdir = std::env::temp_dir().join(format!("fork-gate-stale-w-{pid}"));
    let _ = fs::remove_dir_all(&tmp);
    let _ = fs::remove_dir_all(&wdir);
    let _scratch = Scratch::new(vec![tmp.clone(), wdir.clone()]);
    fs::create_dir_all(&tmp).expect("creazione dir scratch");

    let tmp_str = tmp.display().to_string();
    let wdir_str = wdir.display().to_string();

    // Repo fork: base A, commit vietato B (attribuzione AI), commit pulito C.
    git(&tmp, &["init", "-q", "-b", "main", "."]);
    git(&tmp, &["config", "user.name", "Gate Test"]);
    git(&tmp, &["config", "user.email", "gate@test.local"]);
    git(&tmp, &["config", "commit.gpgsign", "false"]);
    git(&tmp, &["commit", "--allow-empty", "-q", "-m", "base"]);
    // Commit vietato: attribuzione AI nel corpo (needle costruito a frammenti,
    // non letterale: il guardiano non si auto-accusa).
    let body_vietato = format!("{}: Bot <noreply@bot>", ai_vietati()[0].needle);
    git(
        &tmp,
        &[
            "commit",
            "--allow-empty",
            "-q",
            "-m",
            "feat: lavoro vietato",
            "-m",
            body_vietato.as_str(),
        ],
    );
    // B e' ora HEAD. Un bare clone qui fissa W.main = B (il commit vietato):
    // sara' il "remote upstream" SBAGLIATO da cui vengono i ref stale.
    let upstream_wrong = format!("file://{wdir_str}");
    git(
        &std::env::temp_dir(),
        &["clone", "-q", "--bare", tmp_str.as_str(), wdir_str.as_str()],
    );
    let b_sha = git(&tmp, &["rev-parse", "HEAD"]).trim().to_string();
    // Commit pulito C: HEAD avanza oltre B. Sara' l'unico commit "nostro"
    // selezionato (B resta raggiungibile dal ref stale => escluso => nascosto).
    git(
        &tmp,
        &["commit", "--allow-empty", "-q", "-m", "chore: pulito"],
    );

    // Remote upstream -> W (SBAGLIATO), fetch locale (file://, no rete).
    git(
        &tmp,
        &["remote", "add", "upstream", upstream_wrong.as_str()],
    );
    let fetch_report = fetch_upstream_verbose(&tmp);
    // Una plain fetch non crea refs/remotes/upstream/HEAD (non nel refspec
    // refs/heads/*:refs/remotes/upstream/*); se per varianti di git ci fosse,
    // lo si toglie per non confondere la provenienza con un ref non coperto da
    // FETCH_HEAD per ragioni estranee al difetto.
    let _ = git_try(&tmp, &["update-ref", "-d", "refs/remotes/upstream/HEAD"]);
    // set-url all'URL CORRETTO, SENZA re-fetch: la configurazione ora dice
    // openai/codex, ma i ref (e FETCH_HEAD) restano del remote precedente.
    git(
        &tmp,
        &[
            "remote",
            "set-url",
            "upstream",
            "https://github.com/openai/codex.git",
        ],
    );

    // Ref usati dal gate (solo main, in questo fixture).
    let urefs: Vec<String> = git(
        &tmp,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/remotes/upstream",
        ],
    )
    .lines()
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty())
    .collect();

    // (A) Il commit vietato B e' davvero nella storia di HEAD: non e' assente,
    // e' nascosto. E raggiungibile dal ref stale (W.main = B) => classificato
    // "upstream" => escluso dall'ispezione.
    assert!(
        git_try(
            &tmp,
            &["merge-base", "--is-ancestor", b_sha.as_str(), "HEAD"]
        )
        .is_some(),
        "il commit vietato deve essere nella storia di HEAD"
    );
    let reachable_from_stale = git_try(
        &tmp,
        &[
            "merge-base",
            "--is-ancestor",
            b_sha.as_str(),
            "refs/remotes/upstream/main",
        ],
    )
    .is_some();
    assert!(
        reachable_from_stale,
        "il commit vietato deve essere raggiungibile dal ref stale (nascosto)\n{fetch_report}\n{}",
        fetch_diagnostics(&tmp, &wdir)
    );

    // (B) Senza controllo di provenienza: il gate seleziona 1 commit (C, pulito)
    // e trova ZERO colpe — il commit vietato e' nascosto. Questo e' il caso
    // misurato: "un commit selezionato e zero colpe trovate".
    let (visti, colpe) = ispeziona_storia(&tmp, &urefs);
    assert_eq!(
        visti, 1,
        "il gate buggy seleziona esattamente 1 commit (il pulito)"
    );
    assert!(
        colpe.is_empty(),
        "il gate buggy trova ZERO colpe: il vietato e' nascosto dal ref stale, ma le colpe sono: {colpe:?}"
    );

    // (C) Con il controllo di provenienza: URL corretto ma ref stale => la
    // provenienza NON e' provata (FETCH_HEAD registra il remote precedente, non
    // openai/codex) => il gate CADE invece di produrre zero colpe.
    let expected = format!("{}/{}", UPSTREAM_HOST, UPSTREAM_REPO);
    let prov = provenienza_refs_provata(&tmp, &expected);
    assert!(
        prov.is_err(),
        "con URL corretto ma ref stale la provenienza NON e' provata: il gate deve CADRE, non dare \
         zero colpe"
    );
    let msg = prov.unwrap_err().join(" ");
    assert!(
        msg.contains(&expected),
        "il gate dice quale remote attende e come soddisfare la condizione: {msg}"
    );
}

// ---- CONTROLLO NEGATIVO: la radice e' RUNTIME, non il path di compilazione --
//
// Il difetto misurato (2026-08-15): repo_root() calcolava la radice da
// `env!("CARGO_MANIFEST_DIR")` — macro di COMPILAZIONE. Il binario di test
// riusato dalla cache di un worktree POI rimosso panicava col path morto, e il
// gate era verde o rosso a seconda di DOVE era stato compilato, non di cosa
// conteneva l'albero. Le proprieta' da innestare, senza ricreare il worktree
// morto:
// 1. la radice si trova risalendo da QUALUNQUE punto del repo (cwd runtime);
// 2. ogni radice restituita ha un `.git` VERO — mai un'ipotesi;
// 3. when the root is missing, the failure SPEAKS: sources tried, the likely
//    cause, and the remedy. A panic without a remedy here reads
//    come difetto di sanificazione — la caccia sbagliata.
#[test]
fn la_radice_e_runtime_e_il_fallimento_parla() {
    let pid = std::process::id();
    let tmp = std::env::temp_dir().join(format!("fork-gate-root-{pid}"));
    let _ = fs::remove_dir_all(&tmp);
    let _scratch = Scratch::new(vec![tmp.clone()]);
    // Mini repo con una sottodirectory: il gate parte tipicamente da
    // <root>/codex-rs/fork-gate, non dalla radice.
    fs::create_dir_all(tmp.join("codex-rs").join("fork-gate")).expect("creazione dir scratch");
    git(&tmp, &["init", "-q", "-b", "main", "."]);

    // (1) runtime: da una sottodirectory QUALSIASI si risale alla radice.
    let da_dentro = radice_da(&tmp.join("codex-rs").join("fork-gate"))
        .expect("la radice si trova risalendo da qualunque punto del repo");
    assert_eq!(da_dentro, tmp, "la radice trovata e' la directory del .git");

    // (2) mai un'ipotesi: se la ricerca restituisce qualcosa, ha un .git
    // VERO sopra. Da una dir senza .git (fino in cima, su una macchina
    // normal) is None; the assertion still holds on unusual machines —
    // la proprieta' e' la post-condizione, non il caso particolare.
    let fuori = std::env::temp_dir().join(format!("fork-gate-nogit-{pid}"));
    let _ = fs::remove_dir_all(&fuori);
    let _scratch2 = Scratch::new(vec![fuori.clone()]);
    fs::create_dir_all(&fuori).expect("creazione dir scratch");
    if let Some(r) = radice_da(&fuori) {
        assert!(r.join(".git").exists(), "mai una radice senza .git: {r:?}");
    }

    // (3) il fallimento PARLA. Il messaggio e' puro: si esercita su input
    // sintetici senza dipendere dall'ambiente.
    let msg = msg_radice_non_trovata(&[fuori.clone()]);
    assert!(
        msg.contains(&fuori.display().to_string()),
        "il messaggio mostra la fonte provata: {msg}"
    );
    for (perche, pezzo) in [
        (
            "la causa probabile (binario di un worktree rimosso)",
            "worktree",
        ),
        ("il rimedio (ricompilare)", "cargo clean -p fork-gate"),
        (
            "cosa NON e' (non sanificazione)",
            "Non e' un difetto di sanificazione",
        ),
    ] {
        assert!(
            msg.contains(pezzo),
            "il messaggio deve dire {perche}: {msg}"
        );
    }
}

// ---- CONTROLLO NEGATIVO: FETCH_HEAD assente in un worktree, detto per intero --
//
// Il caso misurato (2026-08-15): FETCH_HEAD e' PER-WORKTREE, i ref
// refs/remotes/upstream/* sono CONDIVISI da tutti i checkout del repo. Un gate
// girato in un worktree dove nessuna fetch e' mai stata fatta vede i ref ma
// non puo' provarne la provenienza — e il rosso ambientale si legge come
// difetto di sanificazione se non lo si spiega. Il fixture ricostruisce il
// caso ESATTO con un worktree git vero (remote file://, nessuna rete):
// ref condivisi scaricati dal principale, FETCH_HEAD solo nel principale.
// Il rimedio indicato dal messaggio viene poi ESEGUITO nel worktree del
// fixture, per dimostrare che e' quello giusto: dopo la fetch fatta NEL
// worktree il SUO FETCH_HEAD esiste e la causa si sposta (nel fixture resta
// Err per l'URL file:// — non canonicalizzabile per scelta, un parser
// permissivo fabbrica prove false — ma non e' piu' «assente»: in produzione,
// col remote github reale, e' il punto in cui diventa verde).
#[test]
fn fetch_head_assente_in_un_worktree_e_un_fallimento_che_parla() {
    let pid = std::process::id();
    let base = std::env::temp_dir().join(format!("fork-gate-fh-{pid}"));
    let _ = fs::remove_dir_all(&base);
    let _scratch = Scratch::new(vec![base.clone()]);
    let up = base.join("up.git");
    let repo = base.join("repo");
    let wt = base.join("wt");
    fs::create_dir_all(&repo).expect("creazione dir scratch");

    // Repo con un commit; un bare clone fara' da upstream (file://, no rete).
    git(&repo, &["init", "-q", "-b", "main", "."]);
    git(&repo, &["config", "user.name", "Gate Test"]);
    git(&repo, &["config", "user.email", "gate@test.local"]);
    git(&repo, &["config", "commit.gpgsign", "false"]);
    git(&repo, &["commit", "--allow-empty", "-q", "-m", "base"]);
    git(
        &base,
        &[
            "clone",
            "-q",
            "--bare",
            repo.display().to_string().as_str(),
            up.display().to_string().as_str(),
        ],
    );

    // La fetch avviene NEL REPO PRINCIPALE: FETCH_HEAD nasce li', i ref
    // upstream diventano condivisi.
    git(
        &repo,
        &[
            "remote",
            "add",
            "upstream",
            format!("file://{}", up.display()).as_str(),
        ],
    );
    let fetch_report = fetch_upstream_verbose(&repo);
    let _ = git_try(&repo, &["update-ref", "-d", "refs/remotes/upstream/HEAD"]);

    // Worktree dal principale: vede i ref condivisi, non ha FETCH_HEAD.
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            wt.display().to_string().as_str(),
            "HEAD",
        ],
    );
    let urefs: Vec<String> = git(
        &wt,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/remotes/upstream",
        ],
    )
    .lines()
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty())
    .collect();
    assert!(
        !urefs.is_empty(),
        "i ref upstream sono condivisi: il worktree li vede senza fetch propria (worktree urefs: {urefs:?})\n{fetch_report}\n{}",
        fetch_diagnostics(&repo, &up)
    );
    let fh_rel = git(&wt, &["rev-parse", "--git-path", "FETCH_HEAD"])
        .trim()
        .to_string();
    let fh_path = if Path::new(&fh_rel).is_absolute() {
        PathBuf::from(&fh_rel)
    } else {
        wt.join(&fh_rel)
    };
    assert!(
        !fh_path.exists(),
        "il FETCH_HEAD del worktree non esiste: nessuna fetch e' mai stata fatta qui\n{fetch_report}\n{}",
        fetch_diagnostics(&repo, &up)
    );

    // Il gate in questo worktree: Err PARLANTE, non un generico «non leggibile».
    let expected = format!("{}/{}", UPSTREAM_HOST, UPSTREAM_REPO);
    let prov = provenienza_refs_provata(&wt, &expected);
    let msg = match prov {
        Err(lines) => lines.join(" "),
        Ok(()) => panic!(
            "FETCH_HEAD assente: la provenienza non e' provabile, Err non Ok\n{fetch_report}\n{}",
            fetch_diagnostics(&repo, &up)
        ),
    };
    let fh_str = fh_path.display().to_string();
    for (perche, pezzo) in [
        (
            "QUALE file manca (il path del FETCH_HEAD di QUESTO checkout)",
            fh_str.as_str(),
        ),
        (
            "la causa (FETCH_HEAD per-worktree vs ref condivisi)",
            "per-worktree",
        ),
        (
            "il rimedio (fetch NEL checkout del gate)",
            "git fetch upstream",
        ),
        (
            "cosa NON e' (non sanificazione, non i ref)",
            "Non e' un difetto di sanificazione",
        ),
    ] {
        assert!(
            msg.contains(pezzo),
            "il messaggio deve dire {perche}: {msg}\n{fetch_report}\n{}",
            fetch_diagnostics(&repo, &up)
        );
    }

    // Il rimedio e' quello giusto: fetch NEL WORKTREE (file://, no rete) e il
    // SUO FETCH_HEAD compare.
    git(&wt, &["fetch", "-q", "upstream"]);
    assert!(
        fh_path.exists(),
        "la fetch fatta NEL worktree crea il FETCH_HEAD del worktree\n{fetch_report}\n{}",
        fetch_diagnostics(&repo, &up)
    );
    // E la causa si sposta: non e' piu' «assente» (nel fixture resta Err per
    // l'URL file://, non canonicalizzabile per scelta: e' la dimostrazione
    // che il problema era quello, non un altro).
    let prov2 = provenienza_refs_provata(&wt, &expected);
    let msg2 = match prov2 {
        Err(lines) => lines.join(" "),
        Ok(()) => panic!(
            "col remote file:// del fixture l'URL resta non canonicalizzabile\n{fetch_report}\n{}",
            fetch_diagnostics(&repo, &up)
        ),
    };
    assert!(
        !msg2.contains("FETCH_HEAD assente"),
        "dopo la fetch nel worktree il problema non e' piu' l'assenza: {msg2}\n{fetch_report}\n{}",
        fetch_diagnostics(&repo, &up)
    );
}
