<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import NavIcon from '../components/NavIcon.svelte';
  import HelpTip from '../components/HelpTip.svelte';
  import SaveBadge from '../components/SaveBadge.svelte';
  import { bindAutosave, createAutosave } from '../lib/autosave.svelte';
  import { uiMode } from '../lib/uiMode.svelte';
  import { t } from '../lib/i18n';
  import type { AppConfig, AutoModConfig, ChatRole, ModActionKind, ModLogEntry } from '../lib/types';

  interface Props {
    config: AppConfig;
    modLogs: ModLogEntry[];
    onSave: (next: AppConfig) => Promise<boolean>;
  }

  type Mode = 'off' | 'relaxed' | 'normal' | 'strict' | 'custom';

  let { config, modLogs, onSave }: Props = $props();
  let automod = $state<AutoModConfig>(untrack(() => $state.snapshot(config.automod)));
  let bannedText = $state(untrack(() => config.automod.bannedWords.join(', ')));
  let allowedDomainsText = $state(untrack(() => config.automod.allowedDomains.join(', ')));
  let showAdvanced = $state(false);
  let probe = $state('COMPRÁ SEGUIDORES YA!!! https://spam.example');

  const saver = createAutosave(save);
  const onField = bindAutosave(saver);

  onDestroy(() => {
    void saver.flush();
  });

  const mode = $derived.by<Mode>(() => {
    const banned = automod.bannedWordsRule.enabled;
    const links = automod.antiLinksRule.enabled;
    const caps = automod.antiCapsRule.enabled;
    const spam = automod.antiSpamRule.enabled;
    if (!banned && !links && !caps && !spam) return 'off';
    if (banned && links && caps && spam) return 'strict';
    if (banned && links && !caps && !spam) return 'normal';
    if (!banned && links && !caps && !spam) return 'relaxed';
    return 'custom';
  });

  const bannedWords = $derived(
    bannedText
      .split(',')
      .map((word) => word.trim().toLowerCase())
      .filter(Boolean)
  );

  const allowedDomains = $derived(
    allowedDomainsText
      .split(',')
      .map((domain) => domain.trim().toLowerCase())
      .filter(Boolean)
  );

  function stripEmotes(text: string): string {
    return text.replace(/\[emote:\d+:[^\]]+\]/g, '');
  }

  function containsWord(text: string, word: string): boolean {
    if (!word) return false;
    const escaped = word.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    return new RegExp(`(^|[^\\p{L}\\p{N}])${escaped}([^\\p{L}\\p{N}]|$)`, 'iu').test(text);
  }

  function findLinks(text: string): string[] {
    const explicit = text.match(/(?:https?:\/\/|www\.)\S+/gi) ?? [];
    const bare =
      text.match(
        /\b[a-z0-9-]+(?:\.[a-z0-9-]+)*\.(?:com|net|org|io|gg|tv|xyz|me|co|es|ar|br|mx|cl|live|stream|app|dev|site|shop|store|club|info|biz|ai|ly|to|cc)(?:\/\S*)?\b/gi
      ) ?? [];
    return [...explicit, ...bare].filter((link) => {
      if (/^https?:\/\/|^www\./i.test(link)) return true;
      if (link.includes('/')) return true;
      const tld = link.split('.').pop() ?? '';
      return tld.length !== 2;
    });
  }

  function domainOf(link: string): string {
    return link
      .replace(/^https?:\/\//i, '')
      .replace(/^www\./i, '')
      .split('/')[0]
      .toLowerCase();
  }

  const MODE_COPY: Record<Mode, string> = {
    off: 'No se filtra nada.',
    relaxed: 'Borra links. No silencia a nadie.',
    normal: 'Borra links y palabras prohibidas.',
    strict: 'Además silencia mayúsculas y repeticiones.',
    custom: 'Elegís regla por regla.'
  };

  interface Verdict {
    issues: string[];
    action: ModActionKind | 'none';
    seconds: number;
  }

  const verdict = $derived.by<Verdict>(() => {
    if (!automod.enabled) return { issues: [], action: 'none', seconds: 0 };
    const text = stripEmotes(probe);
    const lower = text.toLowerCase();
    const issues: string[] = [];
    let action: ModActionKind | 'none' = 'none';
    let seconds = 0;

    const takeAction = (kind: ModActionKind, secs: number): void => {
      if (action === 'none') {
        action = kind;
        seconds = secs;
      }
    };

    const links = automod.antiLinksRule;
    if (links.enabled) {
      const forbidden = findLinks(text).some((link) => {
        const domain = domainOf(link);
        return !allowedDomains.some(
          (allowed) => domain === allowed || domain.endsWith(`.${allowed}`)
        );
      });
      if (forbidden) {
        issues.push('Tiene un enlace no permitido');
        takeAction(links.action, links.timeoutSeconds);
      }
    }

    if (automod.bannedWordsRule.enabled) {
      const hit = bannedWords.find((word) => containsWord(lower, word));
      if (hit) {
        issues.push(`Usa una palabra prohibida: "${hit}"`);
        takeAction(automod.bannedWordsRule.action, automod.bannedWordsRule.timeoutSeconds);
      }
    }

    const letters = text.replace(/[^\p{L}]/gu, '');
    if (automod.antiCapsRule.enabled && letters.length >= Math.max(4, automod.capsMinLength)) {
      const upper = letters.replace(/[^\p{Lu}]/gu, '').length;
      const percent = Math.floor((upper / letters.length) * 100);
      if (percent > automod.capsMaxPercent) {
        issues.push(`Tiene ${percent}% de mayúsculas`);
        takeAction(automod.antiCapsRule.action, automod.antiCapsRule.timeoutSeconds);
      }
    }

    if (automod.antiSpamRule.enabled) {
      let streak = 1;
      let maxStreak = 1;
      let prev = '';
      for (const ch of text) {
        if (ch === prev) {
          streak += 1;
          maxStreak = Math.max(maxStreak, streak);
        } else {
          prev = ch;
          streak = 1;
        }
      }
      const repeated = maxStreak > Math.max(4, automod.maxRepeatedChars);
      const symbols = (text.match(/[^\p{L}\p{N}\s]/gu) ?? []).length;
      if (repeated || symbols > Math.max(5, automod.maxSymbols)) {
        issues.push(repeated ? 'Repite letras en exceso' : 'Tiene demasiados símbolos');
        takeAction(automod.antiSpamRule.action, automod.antiSpamRule.timeoutSeconds);
      }
    }

    return { issues, action, seconds };
  });

  const verdictText = $derived.by(() => {
    if (!automod.enabled) return 'La automoderación está apagada.';
    if (verdict.issues.length === 0) return 'Este mensaje pasaría sin problema.';
    if (verdict.action === 'delete') return 'Se borraría el mensaje.';
    if (verdict.action === 'timeout') {
      const mins = Math.max(1, Math.round(verdict.seconds / 60));
      return `Se silenciaría ${mins} min.`;
    }
    if (verdict.action === 'ban') return 'Se expulsaría al usuario.';
    return 'Se filtraría.';
  });

  function applyMode(next: Mode): void {
    if (next === 'custom') return;
    automod.enabled = next !== 'off';
    const banned = automod.bannedWordsRule;
    const links = automod.antiLinksRule;
    const caps = automod.antiCapsRule;
    const spam = automod.antiSpamRule;

    if (next === 'off') {
      banned.enabled = false;
      links.enabled = false;
      caps.enabled = false;
      spam.enabled = false;
    } else if (next === 'relaxed') {
      banned.enabled = false;
      links.enabled = true;
      links.action = 'delete';
      caps.enabled = false;
      spam.enabled = false;
    } else if (next === 'normal') {
      banned.enabled = true;
      banned.action = 'delete';
      links.enabled = true;
      links.action = 'delete';
      caps.enabled = false;
      spam.enabled = false;
    } else {
      banned.enabled = true;
      banned.action = 'timeout';
      banned.timeoutSeconds = 300;
      links.enabled = true;
      links.action = 'timeout';
      links.timeoutSeconds = 300;
      caps.enabled = true;
      caps.action = 'delete';
      spam.enabled = true;
      spam.action = 'timeout';
      spam.timeoutSeconds = 60;
    }
    saver.schedule();
  }

  async function save(): Promise<boolean> {
    const snap = $state.snapshot(automod);
    snap.bannedWords = bannedText
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
    snap.allowedDomains = allowedDomainsText
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
    snap.capsMinLength = Math.max(4, Math.round(Number(snap.capsMinLength) || 14));
    snap.capsMaxPercent = Math.min(100, Math.max(40, Math.round(Number(snap.capsMaxPercent) || 75)));
    snap.maxRepeatedChars = Math.max(4, Math.round(Number(snap.maxRepeatedChars) || 7));
    snap.maxSymbols = Math.max(5, Math.round(Number(snap.maxSymbols) || 12));
    for (const rule of [snap.bannedWordsRule, snap.antiLinksRule, snap.antiCapsRule, snap.antiSpamRule]) {
      rule.timeoutSeconds = Math.max(1, Math.round(Number(rule.timeoutSeconds) || 60));
    }
    return await onSave({ ...$state.snapshot(config), automod: snap });
  }
</script>

<section class="view" oninput={onField} onchange={onField}>
  <div class="view-header">
    <div class="title-line">
      <h1>{t('automod.title')}</h1>
      <HelpTip
        text="KickFlip puede borrar o silenciar mensajes automáticamente. Elegí un modo y probá abajo cómo trataría un mensaje."
        align="left" guideId="automod"
      />
    </div>
    <SaveBadge state={saver.state} />
  </div>

  <div class="panel toolbar">
    <div class="switch-row">
      <label class="switch">
        <input type="checkbox" bind:checked={automod.enabled} />
        <span>Automoderación activa</span>
      </label>
      <span class="state-pill" class:is-ready={automod.enabled} class:is-off={!automod.enabled}>
        {automod.enabled ? 'Activa' : 'Apagada'}
      </span>
    </div>
    <p class="field-hint">Si la apagás, los filtros no actúan; el chat sigue conectado.</p>

    <label class="exempt-field">
      <span class="muted no-wrap">Ignorar a</span>
      <select class="select exempt-select" bind:value={automod.exemptRole as ChatRole}>
        <option value="moderator">Moderadores</option>
        <option value="vip">VIPs</option>
        <option value="subscriber">Suscriptores</option>
      </select>
      <span class="field-hint">Este rol nunca es moderado automáticamente.</span>
    </label>
  </div>

  <div class="mode-panel" data-search="automod-modo">
    <div class="mode-head">
      <h2>Modo de protección</h2>
      <HelpTip
        text="Los modos configuran las 4 reglas de abajo. Si elegís Personalizado, las ajustás una por una."
        guideId="automod"
      />
    </div>

    <div class="mode-options" role="group" aria-label="Modo de protección">
      {#each [
        { id: 'off' as Mode, label: 'Apagado' },
        { id: 'relaxed' as Mode, label: 'Relajado' },
        { id: 'normal' as Mode, label: 'Normal' },
        { id: 'strict' as Mode, label: 'Estricto' },
        { id: 'custom' as Mode, label: 'Personalizado' }
      ] as option (option.id)}
        <button
          type="button"
          class="mode-option"
          class:is-active={mode === option.id}
          aria-pressed={mode === option.id}
          onclick={() => applyMode(option.id)}
        >
          <strong>{option.label}</strong>
          <span class="muted">{MODE_COPY[option.id]}</span>
        </button>
      {/each}
    </div>
  </div>

  {#if !uiMode.simple || mode === 'custom' || mode === 'off'}
    <div class="rules-grid">
      <div class="panel rule-block">
        <div class="rule-head">
          <label class="switch">
            <input type="checkbox" bind:checked={automod.bannedWordsRule.enabled} />
            <span>{t('automod.bannedWords')}</span>
          </label>
          <label class="action-field">
            <span class="micro">Si pasa</span>
            <select class="select small-sel" bind:value={automod.bannedWordsRule.action as ModActionKind}>
              <option value="delete">Borrar</option>
              <option value="timeout">Silenciar</option>
              <option value="ban">Expulsar</option>
            </select>
          </label>
        </div>
        <textarea
          class="textarea"
          rows="3"
          bind:value={bannedText}
          placeholder="palabra1, palabra2, palabra3"
          aria-label="Palabras prohibidas"
          data-search="automod-palabras"
        ></textarea>
        <p class="muted hint-xs">Separadas por coma.</p>
      </div>

      <div class="panel rule-block">
        <div class="rule-head">
          <label class="switch">
            <input type="checkbox" bind:checked={automod.antiLinksRule.enabled} />
            <span>{t('automod.antiLinks')}</span>
          </label>
          <label class="action-field">
            <span class="micro">Si pasa</span>
            <select class="select small-sel" bind:value={automod.antiLinksRule.action as ModActionKind}>
              <option value="delete">Borrar</option>
              <option value="timeout">Silenciar</option>
              <option value="ban">Expulsar</option>
            </select>
          </label>
        </div>
        <input
          class="input"
          type="text"
          bind:value={allowedDomainsText}
          placeholder="Dominios permitidos: kick.com, clips.kick.com"
          aria-label="Dominios permitidos"
        />
        <p class="muted hint-xs">
          Los mods pueden autorizar a alguien con <code class="mono">!permit @usuario</code>.
        </p>
      </div>

      <div class="panel rule-block">
        <div class="rule-head">
          <label class="switch">
            <input type="checkbox" bind:checked={automod.antiCapsRule.enabled} />
            <span>{t('automod.antiCaps')}</span>
          </label>
          <label class="action-field">
            <span class="micro">Si pasa</span>
            <select class="select small-sel" bind:value={automod.antiCapsRule.action as ModActionKind}>
              <option value="delete">Borrar</option>
              <option value="timeout">Silenciar</option>
              <option value="ban">Expulsar</option>
            </select>
          </label>
        </div>
        <p class="muted hint-xs">Cuenta las mayúsculas del mensaje.</p>
      </div>

      <div class="panel rule-block">
        <div class="rule-head">
          <label class="switch">
            <input type="checkbox" bind:checked={automod.antiSpamRule.enabled} />
            <span>{t('automod.antiSpam')}</span>
          </label>
          <label class="action-field">
            <span class="micro">Si pasa</span>
            <select class="select small-sel" bind:value={automod.antiSpamRule.action as ModActionKind}>
              <option value="delete">Borrar</option>
              <option value="timeout">Silenciar</option>
              <option value="ban">Expulsar</option>
            </select>
          </label>
        </div>
        <p class="muted hint-xs">Letras repetidas y lluvia de símbolos.</p>
      </div>
    </div>
  {/if}

  <div class="panel tester" data-search="automod-probar">
    <div class="tester-head">
      <h2>Probar un mensaje</h2>
      <HelpTip
        text="Escribí un mensaje como si lo mandara un viewer y mirá si pasaría o no."
        align="right"
        guideId="automod"
      />
    </div>
    <div class="tester-row">
      <input class="input" type="text" bind:value={probe} data-no-save aria-label="Mensaje de prueba" />
      <span
        class="verdict"
        class:is-ok={automod.enabled && verdict.issues.length === 0}
        class:is-bad={automod.enabled && verdict.issues.length > 0}
      >
        {verdictText}
      </span>
    </div>
    {#if verdict.issues.length > 0}
      <ul class="issues">
        {#each verdict.issues as issue (issue)}
          <li>{issue}</li>
        {/each}
      </ul>
    {/if}
  </div>

  {#if !uiMode.simple}
    <div>
      <button
        type="button"
        class="advanced-toggle"
        class:is-open={showAdvanced}
        onclick={() => (showAdvanced = !showAdvanced)}
        aria-expanded={showAdvanced}
      >
        <span class="chev"><NavIcon name="chevronDown" size={16} /></span>
        <span>Sensibilidad de los filtros</span>
      </button>

      {#if showAdvanced}
        <div class="advanced-box">
          <div class="four-cols">
            <label class="field">
              <span class="muted">Mínimo de letras (mayúsculas)</span>
              <input class="input tabular" type="number" min="4" bind:value={automod.capsMinLength} />
              <span class="field-hint">No revisa mayúsculas en mensajes más cortos.</span>
            </label>
            <label class="field">
              <span class="muted">% máximo de mayúsculas</span>
              <input class="input tabular" type="number" min="40" max="100" bind:value={automod.capsMaxPercent} />
              <span class="field-hint">Si supera este porcentaje, se considera grito.</span>
            </label>
            <label class="field">
              <span class="muted">Letras repetidas máx.</span>
              <input class="input tabular" type="number" min="4" bind:value={automod.maxRepeatedChars} />
              <span class="field-hint">Cuantas más, más permisivo con «holaaaa».</span>
            </label>
            <label class="field">
              <span class="muted">Símbolos máximos</span>
              <input class="input tabular" type="number" min="5" bind:value={automod.maxSymbols} />
              <span class="field-hint">Corta la lluvia de signos y emojis.</span>
            </label>
          </div>
        </div>
      {/if}
    </div>
  {/if}

  <div class="panel">
    <h2>{t('automod.recentLog')}</h2>
    {#if modLogs.length === 0}
      <p class="muted empty-log">{t('automod.emptyLog')}</p>
    {:else}
      <ul class="log-list">
        {#each modLogs as item (item.id)}
          <li class="log-row">
            <strong>@{item.username}</strong>
            <span>{item.reason}</span>
            <span class="muted">{item.action}</span>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</section>

<style>
  .view {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .view-header,
  .toolbar,
  .rule-head,
  .switch-row,
  .tester-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }

  .title-line {
    display: flex;
    align-items: center;
  }

  .switch-row {
    justify-content: flex-start;
  }

  .switch-row .state-pill {
    margin-left: auto;
  }

  .exempt-field {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-shrink: 0;
  }

  .no-wrap {
    white-space: nowrap;
    flex-shrink: 0;
  }

  .exempt-select {
    width: auto;
    min-width: 150px;
  }

  .mode-panel {
    background-color: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .mode-head {
    display: flex;
    align-items: center;
  }

  .mode-options {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 8px;
  }

  .mode-option {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background-color: var(--bg-asphalt);
    text-align: left;
    min-height: 64px;
    color: var(--text-primary);
    transition:
      border-color var(--dur-fast) var(--ease-state),
      background-color var(--dur-fast) var(--ease-state);
  }

  .mode-option .muted {
    font-size: 0.75rem;
    line-height: 1.3;
  }

  .mode-option:hover {
    border-color: var(--border-strong);
  }

  .mode-option.is-active {
    border-color: var(--kick-neon);
    background-color: var(--bg-elevated);
  }

  .rules-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
  }

  .rule-block {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .action-field {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .micro {
    font-size: 0.6875rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-muted);
    font-weight: 600;
    white-space: nowrap;
  }

  .small-sel {
    width: 120px;
    flex-shrink: 0;
  }

  .hint-xs {
    font-size: 0.75rem;
    margin: 0;
  }

  .tester {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .tester-row {
    display: flex;
    gap: 12px;
    align-items: center;
    flex-wrap: wrap;
  }

  .tester-row .input {
    flex: 1;
    min-width: 240px;
  }

  .verdict {
    font-size: var(--text-sm);
    font-weight: 700;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-asphalt);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
  }

  .verdict.is-ok {
    color: var(--accent-success);
    border-color: rgba(68, 228, 0, 0.35);
    background-color: var(--bg-elevated);
  }

  .verdict.is-bad {
    color: var(--accent-warn);
    border-color: rgba(245, 158, 11, 0.45);
    background-color: var(--accent-warn-dim);
  }

  .issues {
    margin: 0;
    padding-left: 18px;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .four-cols {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 10px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .empty-log {
    margin-top: 10px;
  }

  .log-list {
    list-style: none;
    margin: 12px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .log-row {
    display: flex;
    justify-content: space-between;
    padding: 8px 10px;
    background-color: var(--bg-asphalt);
    border-radius: var(--radius-sm);
  }
</style>
