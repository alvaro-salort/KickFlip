<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import NavIcon from '../components/NavIcon.svelte';  import SaveBadge from '../components/SaveBadge.svelte';
  import { api } from '../lib/api';
  import { bindAutosave, createAutosave } from '../lib/autosave.svelte';  import { t } from '../lib/i18n';
  import type { AppConfig, ChatCommand, ChatRole, ChatTimer, ChatbotConfig } from '../lib/types';

  interface Props {
    config: AppConfig;
    onSave: (next: AppConfig) => Promise<boolean>;
    onNotify: (msg: string, kind?: 'success' | 'error' | 'info') => void;
  }

  const VARIABLES = [
    { token: '$(user)', desc: 'Quien escribió el comando en el chat.' },
    { token: '$(touser)', desc: 'Usuario mencionado después del comando (ej. !saludo @ana).' },
    { token: '$(channel)', desc: 'Nombre de tu canal.' },
    { token: '$(args)', desc: 'Todo el texto escrito después del comando.' },
    { token: '$(count)', desc: 'Cuántas veces se usó este comando.' },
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

  let undoItem = $state<
    { kind: 'command'; item: ChatCommand; index: number } | { kind: 'timer'; item: ChatTimer; index: number } | null
  >(null);
  let undoTimer: ReturnType<typeof setTimeout> | null = null;

  const saver = createAutosave(save);
  const onField = bindAutosave(saver);

  onDestroy(() => {
    void saver.flush();
  });

  function scheduleUndoClear(): void {
    if (undoTimer) clearTimeout(undoTimer);
    undoTimer = setTimeout(() => {
      undoItem = null;
      undoTimer = null;
    }, 7000);
  }

  function addCommand(): void {
    const base = 'nuevo';
    let trigger = `!${base}`;
    let n = 2;
    while (chatbot.commands.some((c) => c.trigger.toLowerCase() === trigger.toLowerCase())) {
      trigger = `!${base}${n}`;
      n += 1;
    }
    const item: ChatCommand = {
      id: `cmd_${Date.now()}`,
      trigger,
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
    saver.schedule();
  }

  function removeCommand(id: string): void {
    const index = chatbot.commands.findIndex((c) => c.id === id);
    if (index < 0) return;
    undoItem = { kind: 'command', item: $state.snapshot(chatbot.commands[index]), index };
    chatbot.commands = chatbot.commands.filter((c) => c.id !== id);
    if (expandedCmdId === id) expandedCmdId = null;
    saver.schedule();
    scheduleUndoClear();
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
    saver.schedule();
  }

  function removeTimer(id: string): void {
    const index = chatbot.timers.findIndex((tm) => tm.id === id);
    if (index < 0) return;
    undoItem = { kind: 'timer', item: $state.snapshot(chatbot.timers[index]), index };
    chatbot.timers = chatbot.timers.filter((tm) => tm.id !== id);
    if (expandedTimerId === id) expandedTimerId = null;
    saver.schedule();
    scheduleUndoClear();
  }

  function undoRemove(): void {
    if (!undoItem) return;
    if (undoItem.kind === 'command') {
      const next = [...chatbot.commands];
      next.splice(Math.max(0, Math.min(undoItem.index, next.length)), 0, undoItem.item);
      chatbot.commands = next;
    } else {
      const next = [...chatbot.timers];
      next.splice(Math.max(0, Math.min(undoItem.index, next.length)), 0, undoItem.item);
      chatbot.timers = next;
    }
    undoItem = null;
    if (undoTimer) {
      clearTimeout(undoTimer);
      undoTimer = null;
    }
    saver.schedule();
  }

  function insertVar(target: ChatCommand | ChatTimer, event: Event): void {
    const select = event.currentTarget as HTMLSelectElement;
    const token = select.value;
    if (!token) return;
    if ('response' in target) {
      const separator = target.response && !target.response.endsWith(' ') ? ' ' : '';
      target.response = `${target.response}${separator}${token}`;
    } else {
      const separator = target.message && !target.message.endsWith(' ') ? ' ' : '';
      target.message = `${target.message}${separator}${token}`;
    }
    select.value = '';
    saver.schedule();
  }

  function setAliases(cmd: ChatCommand, raw: string): void {
    cmd.aliases = raw
      .split(',')
      .map((alias) => alias.trim())
      .filter(Boolean)
      .map((alias) => (alias.startsWith('!') ? alias : `!${alias}`));
    saver.schedule();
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
    const ok = await onSave({ ...latest, chatbot: snap });
    return ok;
  }

  async function runTest(): Promise<void> {
    if (!(await save())) return;
    try {
      testOutput = await api.testChatbotCommand(testInput);
    } catch (err) {
      testOutput = '';
      onNotify(String(err), 'error');
    }
  }
</script>

<section class="view" oninput={onField} onchange={onField}>
  <div class="view-header">
    <div class="title-line">
      <h1>{t('chatbot.title')}</h1>
          </div>
    <SaveBadge state={saver.state} />
  </div>

  <div class="panel toolbar">
    <label class="switch">
      <input type="checkbox" bind:checked={chatbot.enabled} />
      <span>Chatbot activo</span>
    </label>

    <div class="segmented" role="group" aria-label="Secciones">
      <button type="button" aria-pressed={tab === 'commands'} onclick={() => (tab = 'commands')}>
        {t('chatbot.tabCommands')}
      </button>
      <button type="button" aria-pressed={tab === 'timers'} onclick={() => (tab = 'timers')}>
        {t('chatbot.tabTimers')}
      </button>
    </div>
  </div>
  <p class="field-hint">
    Si lo apagás, los comandos y los anuncios automáticos dejan de responder, pero el chat sigue conectado.
  </p>

  {#if tab === 'commands'}
    <div class="panel" data-search="chatbot-comandos">
      <div class="section-head">
        <h2>Comandos ({chatbot.commands.length})</h2>
        <button type="button" class="btn btn-secondary" onclick={addCommand}>
          {t('chatbot.addCommand')}
        </button>
      </div>

      <div class="vars-bar">
        <button
          type="button"
          class="vars-toggle"
          aria-expanded={showVarsHelp}
          onclick={() => (showVarsHelp = !showVarsHelp)}
        >
          <NavIcon name="info" size={14} />
          ¿Qué variables puedo usar?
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

      {#if chatbot.commands.length === 0}
        <div class="empty-block">
          <span class="empty-icon"><NavIcon name="bot" size={24} /></span>
          <div>
            <strong>Todavía no hay comandos</strong>
            <p class="muted">Creá uno y probalo abajo, en el chat simulado.</p>
          </div>
          <button type="button" class="btn btn-primary" onclick={addCommand}>Crear el primero</button>
        </div>
      {:else}
        <div class="items-list">
          {#each chatbot.commands as cmd (cmd.id)}
            <div class="item-row">
              <div class="cmd-main">
                <label class="switch cmd-toggle" title="Activar o pausar el comando">
                  <input type="checkbox" bind:checked={cmd.enabled} aria-label="Comando activo" />
                </label>

                <label class="field cmd-trigger">
                  <span class="micro">Si escriben</span>
                  <input class="input mono" type="text" bind:value={cmd.trigger} placeholder="!comando" aria-label="Comando" />
                </label>

                <label class="field cmd-response">
                  <span class="micro">El bot responde</span>
                  <input class="input" type="text" bind:value={cmd.response} placeholder="Respuesta…" aria-label="Respuesta" />
                </label>

                <select
                  class="select var-insert"
                  aria-label="Insertar variable"
                  onchange={(e) => insertVar(cmd, e)}
                >
                  <option value="">＋ Variable</option>
                  {#each VARIABLES as v (v.token)}
                    <option value={v.token}>{v.token}</option>
                  {/each}
                </select>

                  <button
                    type="button"
                    class="btn btn-ghost adv-btn"
                    aria-expanded={expandedCmdId === cmd.id}
                    onclick={() => (expandedCmdId = expandedCmdId === cmd.id ? null : cmd.id)}
                  >
                    <span>Más</span>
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
                        <option value="follower">Seguidores</option>
                        <option value="subscriber">Suscriptores</option>
                        <option value="vip">VIPs</option>
                        <option value="moderator">Mods</option>
                      </select>
                      <span class="field-hint">Rol mínimo para que el bot responda.</span>
                    </label>
                    <label class="field">
                      <span class="muted">Esperar entre usos (seg)</span>
                      <input class="input tabular" type="number" min="0" bind:value={cmd.globalCooldownSecs} />
                      <span class="field-hint">Pausa para todo el chat. 0 = sin pausa.</span>
                    </label>
                    <label class="field">
                      <span class="muted">Esperar por usuario (seg)</span>
                      <input class="input tabular" type="number" min="0" bind:value={cmd.userCooldownSecs} />
                      <span class="field-hint">Pausa para la misma persona.</span>
                    </label>
                    <label class="field">
                      <span class="muted">Veces usado</span>
                      <input class="input tabular" type="number" min="0" bind:value={cmd.counter} />
                      <span class="field-hint">Se puede usar con la variable $(count).</span>
                    </label>
                  </div>
                  <label class="field" style="margin-top: 10px;">
                    <span class="muted">También responde a (separados por coma)</span>
                    <input
                      class="input mono"
                      type="text"
                      value={cmd.aliases.join(', ')}
                      placeholder="!saludo, !hi"
                      oninput={(e) => setAliases(cmd, e.currentTarget.value)}
                    />
                    <span class="field-hint">Cada alias responde igual que el comando principal.</span>
                  </label>
                </div>
              {/if}
            </div>
          {/each}
        </div>

        <div class="simulator" data-search="chatbot-probar">
          <div class="sim-head">
            <strong>Probar en el chat</strong>
            <span class="muted">Escribí un comando y mirá qué responde.</span>
          </div>
          <div class="sim-row">
            <input
              class="input mono"
              type="text"
              bind:value={testInput}
              placeholder="!hola @amigo"
              aria-label="Comando a probar"
              data-no-save
            />
            <button type="button" class="btn btn-secondary shrink-btn" onclick={runTest}>
              {t('chatbot.testCommand')}
            </button>
          </div>
          {#if testOutput}
            <div class="chat-lines" aria-live="polite">
              <div class="chat-line">
                <span class="chat-user">vos</span>
                <span class="chat-msg">{testInput}</span>
              </div>
              <div class="chat-line is-bot">
                <span class="chat-user">KickFlip</span>
                <span class="chat-msg">{testOutput}</span>
              </div>
            </div>
          {/if}
        </div>
      {/if}
    </div>
  {:else}
    <div class="panel" data-search="chatbot-timers">
      <div class="section-head" style="margin-bottom: 14px;">
        <h2>Anuncios automáticos ({chatbot.timers.length})</h2>
        <button type="button" class="btn btn-secondary" onclick={addTimer}>
          {t('chatbot.addTimer')}
        </button>
      </div>

      {#if chatbot.timers.length === 0}
        <div class="empty-block">
          <span class="empty-icon"><NavIcon name="bot" size={24} /></span>
          <div>
            <strong>Todavía no hay anuncios</strong>
            <p class="muted">Un anuncio se repite solo cada cierta cantidad de minutos.</p>
          </div>
          <button type="button" class="btn btn-primary" onclick={addTimer}>Crear el primero</button>
        </div>
      {:else}
        <div class="items-list">
          {#each chatbot.timers as timer (timer.id)}
            <div class="item-row">
              <div class="cmd-main">
                <label class="switch cmd-toggle" title="Activar o pausar el anuncio">
                  <input type="checkbox" bind:checked={timer.enabled} aria-label="Anuncio activo" />
                </label>
                <label class="field cmd-trigger">
                  <span class="micro">Nombre</span>
                  <input class="input" type="text" bind:value={timer.name} placeholder="Nombre" />
                </label>
                <label class="field cmd-response">
                  <span class="micro">Mensaje</span>
                  <input class="input" type="text" bind:value={timer.message} placeholder="Mensaje automático…" />
                </label>
                <select
                  class="select var-insert"
                  aria-label="Insertar variable"
                  onchange={(e) => insertVar(timer, e)}
                >
                  <option value="">＋ Variable</option>
                  {#each VARIABLES as v (v.token)}
                    <option value={v.token}>{v.token}</option>
                  {/each}
                </select>
                  <button
                    type="button"
                    class="btn btn-ghost adv-btn"
                    aria-expanded={expandedTimerId === timer.id}
                    onclick={() => (expandedTimerId = expandedTimerId === timer.id ? null : timer.id)}
                  >
                    <span>Más</span>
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
                      <span class="field-hint">El primer envío espera este intervalo desde que conectás.</span>
                    </label>
                    <label class="field">
                      <span class="muted">Mensajes mínimos antes de enviar</span>
                      <input class="input tabular" type="number" min="0" bind:value={timer.minChatLines} />
                      <span class="field-hint">No anuncia si el chat está quieto. 0 = enviar siempre.</span>
                    </label>
                  </div>
                </div>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</section>

{#if undoItem}
  <div class="undo-bar" role="status" aria-live="polite">
    <span>{undoItem.kind === 'command' ? 'Comando eliminado' : 'Anuncio eliminado'}</span>
    <button type="button" class="btn btn-secondary btn-sm" onclick={undoRemove}>Deshacer</button>
  </div>
{/if}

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

  .title-line {
    display: flex;
    align-items: center;
  }

  .vars-bar {
    display: flex;
    justify-content: flex-start;
    margin: 10px 0 12px;
  }

  .vars-toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-sm);
    color: var(--text-secondary);
    font-weight: 600;
    padding: 4px 0;
    cursor: pointer;
  }

  .vars-toggle:hover {
    color: var(--kick-neon);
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
    align-items: flex-end;
    gap: 8px;
  }

  .cmd-toggle {
    padding-bottom: 8px;
  }

  .field.cmd-trigger,
  .field.cmd-response {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .cmd-trigger {
    width: 150px;
    flex-shrink: 0;
  }

  .cmd-response {
    flex: 1;
    min-width: 140px;
  }

  .micro {
    font-size: 0.6875rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-muted);
    font-weight: 600;
  }

  .var-insert {
    width: 118px;
    flex-shrink: 0;
    font-size: var(--text-sm);
    padding: 8px 6px;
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

  .simulator {
    margin-top: 14px;
    padding-top: 14px;
    border-top: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .sim-head {
    display: flex;
    align-items: baseline;
    gap: 10px;
    flex-wrap: wrap;
  }

  .sim-row {
    display: flex;
    gap: 8px;
    max-width: 620px;
  }

  .shrink-btn {
    flex-shrink: 0;
  }

  .chat-lines {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px;
    border-radius: var(--radius-md);
    background-color: var(--bg-lowest);
    border: 1px solid var(--border-subtle);
    max-width: 620px;
  }

  .chat-line {
    display: flex;
    gap: 8px;
    align-items: baseline;
    font-size: var(--text-sm);
  }

  .chat-user {
    font-weight: 700;
    color: var(--text-secondary);
    flex-shrink: 0;
    min-width: 64px;
  }

  .chat-line.is-bot .chat-user {
    color: var(--kick-neon);
  }

  .chat-msg {
    color: var(--text-primary);
    word-break: break-word;
  }

  .empty-block {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 18px;
    border-radius: var(--radius-md);
    border: 1px dashed var(--border-strong);
    background-color: var(--bg-asphalt);
    flex-wrap: wrap;
  }

  .empty-block strong {
    display: block;
  }

  .empty-block p {
    margin: 2px 0 0;
  }

  .empty-block .btn {
    margin-left: auto;
  }

  .empty-icon {
    width: 42px;
    height: 42px;
    border-radius: 50%;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background-color: var(--bg-elevated);
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .btn-sm {
    padding: 6px 10px;
    font-size: var(--text-sm);
  }

  .undo-bar {
    position: fixed;
    left: 24px;
    bottom: 24px;
    z-index: 95;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 14px;
    border-radius: var(--radius-md);
    background-color: var(--bg-elevated);
    border: 1px solid var(--border-strong);
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.45);
    font-size: var(--text-sm);
  }
</style>
