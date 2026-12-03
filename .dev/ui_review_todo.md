# UI review: forms without dead options

Sweep of every form (Player, calendar, channel settings, graphics, media,
system) for options that have no effect in the current configuration and
other oddities that make the interface hard to understand. Every "no effect"
below was traced in the backend. Line references are for `a3a5b3dc`.

## Principles (apply everywhere)

1. **An option that a choice in the same form makes meaningless disappears**
   (progressive disclosure). Example: recording fields while recording is off.
2. **An option that depends on something elsewhere stays visible but is
   disabled, with one line that says why and where to change it.** Example:
   subtitles without an HLS output; server paths for channel admins.
3. **A fixed value is never shown in a select.** Show it as text or a chip
   with a "Trocar" action.
4. **Actions sit next to their object.** Rename inline (click the name). The
   main actions are visible buttons; an overflow menu only holds secondary ones.
5. **One saving model.** Each form has its own draft, a bar "Alterações não
   salvas – Salvar / Descartar", and a guard when leaving. Fields whose change
   restarts the channel say so before saving.
6. **Destructive actions** use a red button with a verb ("Excluir camada"),
   are confirmed, and sit apart from everyday actions. Red as "no ar" stays
   (broadcast tally convention).
7. **Buttons carry text**, icons alone only where the meaning is universal
   (play, close). Primary/secondary styles are consistent.
8. **Help texts state what actually happens**; everything goes through i18n.

Visual direction: keep the dark, neutral theme and the local fonts (the
console must work offline); dense layout, subtle motion, status colours with
fixed meaning (green = ok, amber = attention/unsaved, red = on air / danger).

## Phase 0 – bugs with an effect on air or on data (hotfix) – done (#15)

- [x] Gerar (library generator) writes into `manager.current_list`, which the
      calendar playout plays from, and into the running config
      (`player/input/folder.rs:82,92`, `api/routes/playlist.rs` generate_for_date).
      Generate into an isolated list and config.
- [x] "Anterior" on the first clip skips forward (`utils/control.rs:179,224`).
- [x] Split video ignores "Ponto de entrada" (`PlayerView.vue` splitClip).
- [x] Timezone chosen when adding a channel is not stored
      (`db/handles/channel.rs:85`).

## Phase 1 – base components, Player, playlists and calendar – done

Base components (used by all later phases):
- [x] Leave guard (`useUnsavedGuard`), destructive variant and verb labels in
      `GenericModal`, `InlineEdit`.
- [x] `UnsavedBar` component and a form field with a disabled-reason line
      (phase 2, where the settings forms need them).

Default playlist:
- [x] Not schedulable: out of the entry select, no "Tocar agora"/"Agendar" in
      its menu and header; backend rejects entries for the default.
- [x] Always loops: no repetition choice while default ("A playlist padrão
      sempre recomeça"); labels never say "Toca uma vez" for the default.
- [x] Star is the toggle "usar como padrão"; making a playlist with entries
      the default lists and removes those entries after confirmation.
- [x] Warn when the default is empty (filler plays) – list, calendar, banner.

Playlists:
- [x] Rename inline in the list and in the editor header; colour in a popover;
      repetition as a switch in the header. Remove the settings modal.
- [x] "Toca uma vez" help: "volta o que estiver por baixo na agenda ou a padrão".
- [x] Delete with red "Excluir" and the number of entries that go with it.

Calendar entry dialog:
- [x] Editing shows the playlist as text + "Trocar playlist".
- [x] "Tocar agora" opens with "Agora" selected.
- [x] Summary says what really follows (computed from the timeline: entry
      underneath, default or filler).
- [x] Weekly repeat: "A partir de" + first real occurrence.
- [x] Cut options: explain that a "toca uma vez" playlist that ends early has
      no cut at the exit; "esperar" help says the calendar shows nominal times.
- [x] Unsaved-changes guard on Esc/close; one delete pattern.
- [x] Labels: "Semana anterior/Próxima semana", status "Agendado"; i18n for
      "∞", "+1 h", "+3 h".

Calendar view:
- [x] Empty default shown as filler; click on default area offers
      "Abrir playlist / Agendar aqui"; whole entry row clickable; legend colours.

Clip dialog by source type:
- [x] File: Entrada/Saída editable, "Duração do arquivo" read-only, áudio,
      gráficos, dividir (from Entrada). Re-measure when the path is typed.
- [x] Web page / live URL: one "Tempo no ar" field; no Entrada, áudio, dividir.
- [x] Live ingest: "Tempo no ar"; no áudio, gráficos, dividir (reason shown).
- [x] "Publicidade" help (only fades the logo around ads).
- [x] Titles "Adicionar clipe"/"Salvar clipe", primary button, delete inside
      the dialog (narrow screens cannot delete today).
- [x] TimePicker accepts ≥ 24 h; spinner buttons labelled.

Generator and import:
- [x] "Duração total" field, no filler padding, no start times in template
      blocks, "Substituir" vs "Adicionar ao final" with confirmation.
- [x] Import: one file, `accept` filter.

Player controls and table:
- [x] "Sincronizar" only while a calendar entry is on air, titled
      "Voltar à posição do horário".
- [x] Tooltip for "Próximo" on the last clip (and a notice when it has nowhere to go).
- [x] "Total" of the playlist on air; preview disabled for web/ingest rows.
- [x] Column "Início" → "Posição"; main length = time on air (out − in).
- [x] "Descartar" confirms.

Backend:
- [x] `GET /api/program/{id}` from the calendar timeline for calendar channels.

## Channel timezone – done (#16)

- [x] Every view follows the timezone of the selected channel (it used the
      one of the first channel).
- [x] Timezone shown on channel cards, player clock, channel switcher,
      calendar, logs and channel list; warning when it differs from the browser.
- [x] Setup and new channels start with the timezone of the browser.

## Phase 2 – channel settings

- [x] One draft per form, scoped save, unsaved bar, leave guard; "reinicia o
      canal" badge on program format, VTT, loudness scope, recording, desktop.
- [x] Processing mode first on the Playout page, explaining folder / calendar
      (local folder) / fixed playlist (URL or .json).
- [x] Playlist section: hidden in folder mode; for calendar channels hide
      day start, infinite and stop threshold, and present length as
      "Duração alvo ao gerar" (or move it into the generator).
- [x] `stop_threshold` only for fixed daily playlists; rewrite `generalHelp`.
- [x] Paths (`task.path`, `recording.path`) disabled for channel admins with
      the reason (backend silently reverts them).
- [x] Task path hidden while the task is off.
- [x] VTT: dummy hidden while VTT is off; fields disabled without an enabled
      HLS output (or moved into the HLS output).
- [x] Detect silence: playlist validation only.
- [x] Shuffle: relabel per mode (filler folder order in playlist mode).
- [x] Extensions vs extra extensions: one field or side by side.
- [x] Playlists path explains its three cases; noted as unused in folder
      mode (kept editable).
- [x] Preview URL disabled when a MoQ output provides the preview.
- [x] Ingest log level moved to Logging; Ingest page removed.
- [x] Audio: regroup advanced fields (compressor, pause detection,
      normalisation, output correction); restart note on scope.
- [x] Recording: fields hidden while off; "0 = resolução do programa";
      disabled source outputs marked; path for global admins only.
- [x] Recording: program size or both sizes of its own.
- [x] Outputs: MoQ without muxer options and metadata; native HLS without
      metadata; second HLS output blocked with reason; "Variante da origem";
      disabled outputs collapsed; HLS settings before Advanced; remove asks;
      stream URL required; program format moved here; `tune` of older
      profiles shown as off and no longer filled in on open.
- [x] Outputs: HLS muxer options as a list of allowed keys; desktop size
      named as the window size (in fullscreen it applies when leaving it);
      codec names such as "H.264 · libx264".
- [x] Save bar submits the form, so required fields are checked first.
- [x] Translations: "Infinit", "Detect Silence", "Shuffle", 10 advanced audio
      labels, HLS variant placeholders; "Lista de reprodução" vs "Playlist".

## Phase 3 – graphics, media and system

Text overlay:
- [x] Message disabled with "O texto vem do nome do clipe" when the filename
      option is on; regex field in its place with help.
- [x] "Tirar texto do ar" button; presets with labelled buttons, placeholder,
      rename; "Persistente" reason; X controls disabled while scrolling;
      "Margem interna do fundo"; dirty marker. (One repeat order: left as is.)

Manual graphics:
- [x] Layer id automatic (no overwrite); confirm "Remover" / "Remover todos",
      moved away from Iniciar/Mostrar; rename inline; "Ordem de empilhamento";
      show/hide reflects state; "Aplicar layout e fades" says what it skips.

Playlist graphics:
- [x] GIF/video repetition only for animated sources; cycle repeat needs a
      duration (reason shown); keep fields when changing the action;
      confirmations; JSON panel behind Advanced.
- [x] Size starts at the source size; without one the source size is shown.

Logo:
- [x] Missing file warned at the source field; fields collapsed while off;
      custom size expression as a chip with "Editar expressão"; role reason.
      Cache setting kept on its own tab: it applies to all graphics.

Live inputs and web pages:
- [x] Confirm protocol change (link stops working); one link field with
      Editar/Gerar; priority only for "Assim que conectar"; protocol-specific
      option hints; "Ativa" first, validity disabled while inactive.
- [x] Web step seconds labelled per action (pause vs max wait, 0 = default);
      seconds for fullscreen with element; "ocultar valor" only for typing;
      audio capability note; test duration note.

Media:
- [x] File vs folder from the server, "Excluir também todo o conteúdo" with
      count; "Mover…" action; upload modal states; duplicate-folder check.

Users, notifications, setup, channels:
- [x] Role editable by global admins (backend + UI) as a choice Usuário /
      Admin de canal / Admin global; correct validation messages.
- [x] 2FA disabled with reason and link when mail is not configured.
- [x] Notifications: active badge, "Enviar e-mail de teste", "Remover senha";
      Save not red; discard confirmed.
- [x] Setup: 2FA only with complete SMTP; resulting shared paths shown.
- [x] Channels: rename inline; default name translated; deletion reason visible.
- [x] Logging: translated levels, labelled buttons. Header gear goes to the
      system overview.
