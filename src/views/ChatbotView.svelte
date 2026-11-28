<script lang="ts">
  import { untrack } from 'svelte';
  import NavIcon from '../components/NavIcon.svelte';
  import { api } from '../lib/api';
  import { t } from '../lib/i18n';
  import type { AppConfig, ChatCommand, ChatRole, ChatTimer, ChatbotConfig } from '../lib/types';

  interface Props {
    config: AppConfig;
    onSave: (next: AppConfig) => Promise<boolean>;
    onNotify: (msg: string) => void;
  }

  const VARIABLES = [
    { token: '$(user)', desc: 'Quien escribió el comando en el chat.' },
    { token: '$(touser)', desc: 'Usuario mencionado después del comando (ej. !saludo @ana).' },
    { token: '$(channel)', desc: 'Nombre de tu canal.' },
    { token: '$(args)', desc: 'Todo el texto escrito después del comando.' },
    { token: '$(count)', desc: 'Contador automático de veces que se usó este comando.' },
    { token: '$(uptime)', desc: 'Tiempo que llevás transmitiendo en vivo.' },
    { token: '$(viewers)', desc: 'Cantidad actual de espectadores.' },
    { token: '$(followers)', desc: 'Total de seguidores del canal.' },
    { token: '$(song)', desc: 'Canción que está sonando ahora.' },
    { token: '$(queue)', desc: 'Próximas canciones en la cola de pedidos.' },
    { token: '$(random 1-100)', desc: 'Número al azar entre 1 y 100.' }
  ];

  let { config, onSave, onNotify }: Props = $props();
  let chatbot = $state<ChatbotConfig>(untrack(() => $state.snapshot(config.chatbot)));
  let tab = $state<'commands' | 'timers'>('commands');
  let showVarsHelp = $state(false);
  let expandedCmdId = $state<string | null>(null);
  let expandedTimerId = $state<string | null>(null);
  let testInput = $state('!hola');
  let testOutput = $state('');

  function addCommand(): void {
    const item: ChatCommand = {
      id: `cmd_${Date.now()}`,
      trigger: '!nuevo',
      aliases: [],
      response: 'Respuesta para $(user)',
      enabled: true,
      minRole: 'everyone',
      globalCooldownSecs: 3,
      userCooldownSecs: 8,
      counter: 0
    };
    chatbot.commands = [...chatbot.commands, item];
    expandedCmdId = item.id;
  }

  function removeCommand(id: string): void {
    chatbot.commands = chatbot.commands.filter((c) => c.id !== id);
    if (expandedCmdId === id) expandedCmdId = null;
  }

  function addTimer(): void {
    const item: ChatTimer = {
      id: `timer_${Date.now()}`,
      name: 'Nuevo anuncio',
      message: '¡Seguí el canal para no perderte ningún directo!',
      enabled: true,
      intervalMinutes: 15,
      minChatLines: 5
    };
    chatbot.timers = [...chatbot.timers, item];
    expandedTimerId = item.id;
  }

  function removeTimer(id: string): void {
    chatbot.timers = chatbot.timers.filter((tm) => tm.id !== id);
    if (expandedTimerId === id) expandedTimerId = null;
  }

  async function copyVar(token: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(token);
      onNotify(`Variable ${token} copiada`);
    } catch (err) {
      onNotify(String(err));
    }
  }

  async function save(): Promise<boolean> {
    const latest = $state.snapshot(config);
    const snap = $state.snapshot(chatbot);
    snap.commands = snap.commands.map((cmd) => ({
      ...cmd,
      globalCooldownSecs: Math.max(0, Math.round(Number(cmd.globalCooldownSecs) || 0)),
      userCooldownSecs: Math.max(0, Math.round(Number(cmd.userCooldownSecs) || 0)),
      counter: Math.max(0, Math.round(Number(cmd.counter) || 0))
    }));
    snap.timers = snap.timers.map((tm) => ({
      ...tm,
      intervalMinutes: Math.max(1, Math.round(Number(tm.intervalMinutes) || 1)),
      minChatLines: Math.max(0, Math.round(Number(tm.minChatLines) || 0))
    }));
    chatbot = snap;
    return await onSave({ ...latest, chatbot: snap });
  }

  async function runTest(): Promise<void> {
    if (!(await save())) return;
    try {
      testOutput = await api.testChatbotCommand(testInput);
    } catch (err) {
      testOutput = '';
      onNotify(String(err));
    }
  }
</script>

<section class="view">
  <div class="view-header">
    <div>
      <h1>{t('chatbot.title')}</h1>
      <p class="muted">{t('chatbot.subtitle')}</p>
    </div>
    <button type="button" class="btn btn-primary" onclick={save}>Guardar Chatbot</button>
  </div>

  <div class="panel toolbar">
    <label class="switch">
      <input type="checkbox" bind:checked={chatbot.enabled} />
      <span>Chatbot activo</span>
    </label>

    <div class="segmented" role="group">
      <button type="button" aria-pressed={tab === 'commands'} onclick={() => (tab = 'commands')}>
        {t('chatbot.tabCommands')}
      </button>
      <button type="button" aria-pressed={tab === 'timers'} onclick={() => (tab = 'timers')}>
        {t('chatbot.tabTimers')}
      </button>
    </div>
  </div>

  {#if tab === 'commands'}
    <div class="panel">
      <div class="section-head">
        <h2>Comandos ({chatbot.commands.length})</h2>
        <button type="button" class="btn btn-secondary" onclick={addCommand}>
          {t('chatbot.addCommand')}
        </button>
      </div>

      <div class="vars-bar">
        <div class="vars-chips">
          <span class="muted">Variables:</span>
          {#each VARIABLES as v (v.token)}
            <button
              type="button"
              class="var-chip mono"
              title={`${v.desc} (Clic para copiar)`}
              onclick={() => copyVar(v.token)}
            >
              {v.token}
            </button>
          {/each}
        </div>
        <button
          type="button"
          class="info-btn"
          aria-label="Ver qué hace cada variable"
          title="¿Qué hace cada variable?"
          aria-expanded={showVarsHelp}
          onclick={() => (showVarsHelp = !showVarsHelp)}
        >
          <NavIcon name="info" size={16} />
        </button>
      </div>

      {#if showVarsHelp}
        <div class="vars-guide">
          {#each VARIABLES as v (v.token)}
            <div class="guide-item">
              <code class="mono guide-token">{v.token}</code>
              <span class="muted">{v.desc}</span>
            </div>
          {/each}
        </div>
      {/if}

      <div class="items-list">
        {#each chatbot.commands as cmd (cmd.id)}
          <div class="item-row">
            <div class="cmd-main">
              <label class="switch">
                <input type="checkbox" bind:checked={cmd.enabled} aria-label="Comando activo" />
              </label>
              <input class="input cmd-trigger" type="text" bind:value={cmd.trigger} placeholder="!comando" />
              <input class="input cmd-response" type="text" bind:value={cmd.response} placeholder="Respuesta..." />
              <button
                type="button"
                class="btn btn-ghost adv-btn"
                aria-expanded={expandedCmdId === cmd.id}
                onclick={() => (expandedCmdId = expandedCmdId === cmd.id ? null : cmd.id)}
              >
                <span>Avanzado</span>
                <span class="chev" class:is-rotated={expandedCmdId === cmd.id}>
                  <NavIcon name="chevronDown" size={15} />
                </span>
              </button>
              <button type="button" class="btn btn-danger" onclick={() => removeCommand(cmd.id)}>
                Borrar
              </button>
            </div>

            {#if expandedCmdId === cmd.id}
              <div class="advanced-box adv-nested">
                <div class="adv-grid-4">
                  <label class="field">
                    <span class="muted">Quién puede usarlo</span>
                    <select class="select" bind:value={cmd.minRole as ChatRole}>
                      <option value="everyone">Todos</option>
                      <option value="follower">Followers</option>
                      <option value="subscriber">Subs</option>
                      <option value="vip">VIPs</option>
                      <option value="moderator">Mods</option>
                    </select>
                  </label>
                  <label class="field">
                    <span class="muted">Espera global (seg)</span>
                    <input class="input tabular" type="number" min="0" bind:value={cmd.globalCooldownSecs} />
                  </label>
                  <label class="field">
                    <span class="muted">Espera por usuario (seg)</span>
                    <input class="input tabular" type="number" min="0" bind:value={cmd.userCooldownSecs} />
                  </label>
                  <label class="field">
                    <span class="muted">Contador actual</span>
                    <input class="input tabular" type="number" min="0" bind:value={cmd.counter} />
                  </label>
                </div>
              </div>
            {/if}
          </div>
        {/each}
      </div>

      <div class="row-divider test-bar">
        <input class="input" type="text" bind:value={testInput} placeholder="!hola @amigo" />
        <button type="button" class="btn btn-secondary shrink-btn" onclick={runTest}>
          {t('chatbot.testCommand')}
        </button>
      </div>
      {#if testOutput}
        <p class="test-reply">{testOutput}</p>
      {/if}
    </div>
  {:else}
    <div class="panel">
      <div class="section-head" style="margin-bottom: 14px;">
        <h2>Timers automáticos ({chatbot.timers.length})</h2>
        <button type="button" class="btn btn-secondary" onclick={addTimer}>
          {t('chatbot.addTimer')}
        </button>
      </div>

      <div class="items-list">
        {#each chatbot.timers as timer (timer.id)}
          <div class="item-row">
            <div class="cmd-main">
              <label class="switch">
                <input type="checkbox" bind:checked={timer.enabled} aria-label="Timer activo" />
              </label>
              <input class="input cmd-trigger" type="text" bind:value={timer.name} placeholder="Nombre" />
              <input class="input cmd-response" type="text" bind:value={timer.message} placeholder="Mensaje automático..." />
              <button
                type="button"
                class="btn btn-ghost adv-btn"
                aria-expanded={expandedTimerId === timer.id}
                onclick={() => (expandedTimerId = expandedTimerId === timer.id ? null : timer.id)}
              >
                <span>Avanzado</span>
                <span class="chev" class:is-rotated={expandedTimerId === timer.id}>
                  <NavIcon name="chevronDown" size={15} />
                </span>
              </button>
              <button type="button" class="btn btn-danger" onclick={() => removeTimer(timer.id)}>
                Borrar
              </button>
            </div>

            {#if expandedTimerId === timer.id}
              <div class="advanced-box adv-nested">
                <div class="adv-grid-2">
                  <label class="field">
                    <span class="muted">Cada cuántos minutos</span>
                    <input class="input tabular" type="number" min="1" bind:value={timer.intervalMinutes} />
                  </label>
                  <label class="field">
                    <span class="muted">Mensajes mínimos en chat antes de enviar</span>
                    <input class="input tabular" type="number" min="0" bind:value={timer.minChatLines} />
                  </label>
                </div>
              </div>
            {/if}
          </div>
        {/each}
      </div>
    </div>
  {/if}
</section>

<style>
  .view {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .view-header,
  .toolbar,
  .section-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }

  .vars-bar {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
    margin: 12px 0 14px;
    flex-wrap: wrap;
  }

  .vars-chips {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    flex: 1;
  }

  .var-chip {
    padding: 2px 8px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-asphalt);
    border: 1px solid var(--border-subtle);
    font-size: 0.75rem;
    color: var(--text-primary);
    transition: border-color var(--dur-fast) var(--ease-state);
  }

  .var-chip:hover {
    border-color: var(--kick-neon);
    color: var(--kick-neon);
  }

  .info-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border-radius: var(--radius-sm);
    background-color: var(--bg-asphalt);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .info-btn:hover {
    color: var(--text-primary);
    border-color: var(--border-strong);
  }

  .vars-guide {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px 16px;
    padding: 12px 14px;
    margin-bottom: 14px;
    border-radius: var(--radius-md);
    background-color: var(--bg-asphalt);
    border: 1px solid var(--border-subtle);
  }

  .guide-item {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }

  .guide-token {
    color: var(--kick-neon);
    font-size: 0.78rem;
    white-space: nowrap;
  }

  .items-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .item-row {
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-asphalt);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .cmd-main {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .cmd-trigger {
    width: 145px;
    flex-shrink: 0;
  }

  .cmd-response {
    flex: 1;
    min-width: 160px;
  }

  .adv-btn {
    padding: 0 10px;
    flex-shrink: 0;
  }

  .chev {
    display: inline-flex;
    transition: transform var(--dur-fast) var(--ease-state);
  }

  .chev.is-rotated {
    transform: rotate(180deg);
  }

  .adv-nested {
    background-color: var(--bg-surface);
  }

  .adv-grid-4 {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 10px;
  }

  .adv-grid-2 {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: 10px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .test-bar {
    display: flex;
    gap: 8px;
  }

  .shrink-btn {
    flex-shrink: 0;
  }

  .test-reply {
    margin-top: 10px;
    color: var(--kick-neon);
    font-weight: 600;
  }
</style>
