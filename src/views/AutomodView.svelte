<script lang="ts">
  import { untrack } from 'svelte';
  import NavIcon from '../components/NavIcon.svelte';
  import { t } from '../lib/i18n';
  import type { AppConfig, AutoModConfig, ChatRole, ModActionKind, ModLogEntry } from '../lib/types';

  interface Props {
    config: AppConfig;
    modLogs: ModLogEntry[];
    onSave: (next: AppConfig) => Promise<boolean>;
  }

  let { config, modLogs, onSave }: Props = $props();
  let automod = $state<AutoModConfig>(untrack(() => $state.snapshot(config.automod)));
  let bannedText = $state(untrack(() => config.automod.bannedWords.join(', ')));
  let allowedDomainsText = $state(untrack(() => config.automod.allowedDomains.join(', ')));
  let showAdvanced = $state(false);

  async function save(): Promise<void> {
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
    automod = snap;
    await onSave({ ...$state.snapshot(config), automod: snap });
  }
</script>

<section class="view">
  <div class="view-header">
    <div>
      <h1>{t('automod.title')}</h1>
      <p class="muted">{t('automod.subtitle')}</p>
    </div>
    <button type="button" class="btn btn-primary" onclick={save}>Guardar Automod</button>
  </div>

  <div class="panel toolbar">
    <label class="switch">
      <input type="checkbox" bind:checked={automod.enabled} />
      <span>Automoderación activa</span>
    </label>

    <label class="exempt-field">
      <span class="muted no-wrap">Inmune desde</span>
      <select class="select exempt-select" bind:value={automod.exemptRole as ChatRole}>
        <option value="moderator">Moderadores</option>
        <option value="vip">VIPs</option>
        <option value="subscriber">Suscriptores</option>
      </select>
    </label>
  </div>

  <div class="rules-grid">
    <div class="panel rule-block">
      <div class="rule-head">
        <label class="switch">
          <input type="checkbox" bind:checked={automod.bannedWordsRule.enabled} />
          <span>{t('automod.bannedWords')}</span>
        </label>
        <select class="select small-sel" bind:value={automod.bannedWordsRule.action as ModActionKind}>
          <option value="delete">Borrar</option>
          <option value="timeout">Timeout</option>
          <option value="ban">Ban</option>
        </select>
      </div>
      <textarea
        class="textarea"
        rows="3"
        bind:value={bannedText}
        placeholder="palabra1, palabra2, palabra3"
      ></textarea>
    </div>

    <div class="panel rule-block">
      <div class="rule-head">
        <label class="switch">
          <input type="checkbox" bind:checked={automod.antiLinksRule.enabled} />
          <span>{t('automod.antiLinks')}</span>
        </label>
        <select class="select small-sel" bind:value={automod.antiLinksRule.action as ModActionKind}>
          <option value="delete">Borrar</option>
          <option value="timeout">Timeout</option>
          <option value="ban">Ban</option>
        </select>
      </div>
      <input
        class="input"
        type="text"
        bind:value={allowedDomainsText}
        placeholder="Dominios permitidos: kick.com, clips.kick.com"
      />
      <p class="muted">Los mods pueden autorizar temporalmente con !permit @usuario.</p>
    </div>

    <div class="panel rule-block">
      <div class="rule-head">
        <label class="switch">
          <input type="checkbox" bind:checked={automod.antiCapsRule.enabled} />
          <span>{t('automod.antiCaps')}</span>
        </label>
        <select class="select small-sel" bind:value={automod.antiCapsRule.action as ModActionKind}>
          <option value="delete">Borrar</option>
          <option value="timeout">Timeout</option>
          <option value="ban">Ban</option>
        </select>
      </div>
      <p class="muted">Evita mensajes escritos mayormente en mayúsculas.</p>
    </div>

    <div class="panel rule-block">
      <div class="rule-head">
        <label class="switch">
          <input type="checkbox" bind:checked={automod.antiSpamRule.enabled} />
          <span>{t('automod.antiSpam')}</span>
        </label>
        <select class="select small-sel" bind:value={automod.antiSpamRule.action as ModActionKind}>
          <option value="delete">Borrar</option>
          <option value="timeout">Timeout</option>
          <option value="ban">Ban</option>
        </select>
      </div>
      <p class="muted">Bloquea letras repetidas en exceso y lluvia de símbolos.</p>
    </div>
  </div>

  <div>
    <button
      type="button"
      class="advanced-toggle"
      class:is-open={showAdvanced}
      onclick={() => (showAdvanced = !showAdvanced)}
      aria-expanded={showAdvanced}
    >
      <span class="chev"><NavIcon name="chevronDown" size={16} /></span>
      <span>Opciones avanzadas (sensibilidad de filtros)</span>
    </button>

    {#if showAdvanced}
      <div class="advanced-box">
        <div class="four-cols">
          <label class="field">
            <span class="muted">Mínimo de letras (mayúsculas)</span>
            <input class="input tabular" type="number" min="4" bind:value={automod.capsMinLength} />
          </label>
          <label class="field">
            <span class="muted">% máximo mayúsculas</span>
            <input class="input tabular" type="number" min="40" max="100" bind:value={automod.capsMaxPercent} />
          </label>
          <label class="field">
            <span class="muted">Caracteres repetidos máx.</span>
            <input class="input tabular" type="number" min="4" bind:value={automod.maxRepeatedChars} />
          </label>
          <label class="field">
            <span class="muted">Símbolos máximos</span>
            <input class="input tabular" type="number" min="5" bind:value={automod.maxSymbols} />
          </label>
        </div>
      </div>
    {/if}
  </div>

  <div class="panel">
    <h2>{t('automod.recentLog')}</h2>
    {#if modLogs.length === 0}
      <p class="muted" style="margin-top: 10px;">{t('automod.emptyLog')}</p>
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
  .rule-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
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

  .rules-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
  }

  .rule-block {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .small-sel {
    width: 130px;
    flex-shrink: 0;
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
