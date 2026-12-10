# Phase 0 characterization tests (R2.0 / R3.0 / extensible phase 0)

New integration tests that pin current behaviour before the typed-id, edit-journal, typed-payload and persistence refactors. They use the public `putiacnc_core` API only and change no production code; a test that pins surprising behaviour carries a `// characterization: current behaviour, see …` comment, and a later behaviour-change PR flips it with the maintainer decision that allows it. Coordinating log: [`phase-0-baseline.md`](phase-0-baseline.md).

Files: `tests/arch_persistence.rs` (19 tests), `tests/arch_ids.rs` (13), `tests/arch_history.rs` (19), `tests/arch_settings.rs` (17), `tests/history_memory.rs` (1 + 1 ignored measurement). The gate results are in the baseline log, section 3.

Added by the coordinator after the table below was written:

| file | test | behaviour pinned |
|---|---|---|
| arch_persistence | old_positional_tabs_become_evenly_spaced_tabs_and_stay_so_after_a_save | **fixed (F2)**: old `tabPts[].l` anchors are dropped and the manual list cleared, so the profile cuts evenly spaced tabs; after one save `old_tab_note` finds nothing |
| arch_persistence | an_operation_without_a_type_refuses_the_file_and_names_it | **fixed (F8)**: a missing `type` refuses the file ("Operation 2 has no type.") |
| arch_history | undo_never_lowers_the_operation_counter_so_an_undone_operation_id_is_not_handed_out_again | **fixed (F4)**: undo keeps the larger `oid`; the next `add_operation` takes a new id |
| arch_history | duplicate_or_missing_operation_ids_are_refused_on_load | **fixed (F7)**: a repeated or zero operation id refuses the file, naming the operation |
| history_memory | snapshot_history_is_capped_and_whole_project | 60-step cap, every step a whole-project snapshot, a gesture is one step |

| test | behaviour pinned |
|---|---|
| every_checked_in_project_round_trips_and_saves_idempotently | all 22+ projects (tests/data/*.json with app=putia-cnc, tests/fixtures/old-project/*, examples/projects/*): load->save->load == (struct and serde Value), second save byte-identical to first |
| every_sample_project_round_trips_and_saves_idempotently | the 5 samples x mm/inch: first load differs only by float ulps (see surprise S1), then a fixed point |
| the_blank_project_round_trips | `blank_project()` round-trips exactly |
| unknown_keys_load_and_are_dropped_on_save | unknown keys at file/data/op/params/shape/stock level load fine and are NOT written back (`exported` too); known data unchanged (S2) |
| an_unknown_operation_type_refuses_the_file_and_names_it | unknown `type` -> Err naming the type and op number |
| a_file_of_another_app_or_without_data_is_refused | wrong/missing `app`, missing `data`, non-JSON -> Err |
| a_minimal_file_loads_with_defaults | `{"app","data":{"stock":{w,h,t}}}` loads; serde defaults (wood/ll/top, 0 counters); saved key set = act,job,loops,oid,ops,stock,tools |
| operation_id_wire_forms_of_a_shape | read: `op:0`->[], `op:N`->[N], array dedup/sort/zero-drop, alias `ops`; write: always `op`, [] -> `0`, [x] -> `x`, many -> array; refs to missing ops (incl. negative) dropped on load |
| load_repairs_dangling_references | load drops shape->missing-op links, tabs on missing/0/reserved/unlinked shapes (manual mode stays `Some([])`), stale hidden_ops; missing `act` -> first op |
| view_fields_and_counters_are_saved | act, oid, hidden_ops, sid are persisted (sid even with no shapes) |
| oid_is_not_raised_to_the_largest_operation_id_on_load | oid stays below an op id in use after load; adders use max(oid, max id)+1 (S3) |
| project_wide_air_cut_moves_onto_every_operation_on_load | `job.air` -> every `op.p.air`, job.air cleared |
| a_job_dialect_without_a_machine_gets_a_machine_copy_without_a_post | `job.post`/`job.numbered` w/o machine -> `machine` with `post: None`; old key not written back; neither key -> no machine |
| save_does_not_normalize_so_an_expansion_would_write_reserved_ids | `save_project` writes ids >= EXPANDED_ID if handed an expansion; load renumbers them (S4) |
| save_writes_no_id_for_an_unnumbered_shape_and_load_numbers_it | id 0 / sid 0 skipped on save; load assigns 1 / sid 1 |
| checked_in_projects_load_already_normalized | loading checked-in files renumbers no shape |
| old_project_fixtures_keep_their_machine_copy_unconverted | pre-0.8 fixtures: machine `post` written back as read (no legacy reader) |
| the_fixture_list_is_what_this_file_expects | guard: the file glob includes parts/oval-sign/holder_clamp, excludes snapshots/op_card_rows |

## tests/arch_ids.rs (id space, expansion)
| test | behaviour pinned |
|---|---|
| the_shape_id_counter_survives_deletion_save_and_load_so_no_id_is_reused | delete keeps sid; save/load keeps sid; `ids::fresh` after reload returns max+1 of the old high-water mark |
| undo_keeps_the_counter_and_a_reopened_document_has_no_history | undo never lowers sid; sid saved with no shapes; `Document::new` has empty history |
| colliding_ids_across_collections_are_renumbered_in_slot_order | shape 5 / Part 5 / Part shape 5 / instance 5 -> 5,6,7,8, sid 8; **fixed (F6)**: `instance.part` follows to 6 (S5) |
| loading_a_part_whose_id_collides_with_a_shape_keeps_the_part_and_its_instance | same file through load: **fixed (F6)**, Part 6 and its instance are kept (S5) |
| a_tab_on_a_repeated_shape_id_stays_with_the_first_shape | duplicate shape ids: first keeps id, tab stays on it, second -> 8 |
| a_part_tab_follows_its_renumbered_part_shape | Part shape colliding with a top-level id is renumbered; **fixed (F6)**: its PartTabPt follows it (S6) |
| the_shared_id_space_counts_shapes_parts_part_shapes_and_instances | parts fixture: all_ids = {1..8}; fresh -> 9 |
| expanded_ids_are_a_fixed_hash_of_where_the_shape_came_from | exact `expanded_id` values for 4 inputs (FNV-1a over le bytes, top bit set) |
| expansion_provenance_maps_every_synthetic_shape_back_to_its_source | every synthetic id = expanded_id(inst/0, arr, col, row, src); provenance names existing shape/instance/array; counts (1 own, 2 array copies, 16 instance shapes); ids unique |
| expansion_is_deterministic_and_display_uses_the_cutting_ids | for_cutting twice equal; `cutting` == for_cutting data; for_display gives the same id for the same (shape, instance, cell) |
| expansion_allocates_no_id_and_leaves_the_project_alone | expansion does not mutate project or sid; next Document id = sid+1 |
| a_reserved_id_selected_from_the_canvas_selects_nothing_in_the_document | synthetic id -> `ids::positions` empty; undo prunes it from the selection |
| add_operation_on_a_part_shape_links_the_part_shape_not_a_synthetic_one | linking a Part shape -> 4 cut copies (3 instances + array copy), all with provenance to it |

## tests/arch_history.rs (Document undo/redo, dirty, syncs, gestures)
| test | behaviour pinned |
|---|---|
| a_drawing_undo_refuses_a_mixed_step_while_a_later_project_step_is_there | **fixed (F3)**: Scope::Drawing refuses a Both step under a later Project step (`History::blocked`); Scope::All takes both back in order (S7) |
| a_drawing_undo_that_would_drop_a_later_tab_is_refused | **fixed (F3)**: a drawing step whose fix-up would change the rest (drop a later tab) is refused (`Document::step_refused`) (S8) |
| a_new_edit_forgets_the_redo_steps_of_its_own_part_only | rest edit keeps Drawing redo, drawing edit keeps Project redo, mixed edit clears all |
| a_kept_drawing_redo_after_a_rest_edit_restores_only_the_drawing | kept drawing redo does not overwrite the newer rest edit |
| nothing_to_step_returns_none_and_changes_nothing | empty/out-of-scope undo/redo -> None, no version bump, not dirty |
| undo_back_to_the_saved_state_is_still_dirty | undo to saved data -> dirty=true; mark_saved clears flag, sets path + saved copy, keeps history (S9) |
| an_edit_that_ends_where_the_document_was_saved_is_dirty_and_one_step | dirty is "any change", not compare-with-saved (S9) |
| a_tool_sync_records_no_step_but_an_earlier_rest_undo_reverts_it | sync_tools: no step, dirty when asked; undoing an earlier rest step reverts the sync; redo restores it (S10) |
| a_drawing_undo_leaves_a_tool_sync_alone | Drawing-scope undo does not touch synced tools |
| a_machine_sync_records_no_step_follows_the_dirty_flag_it_is_given_and_is_undone_with_the_rest | sync_machine(mark=false): bump, not dirty, no step; earlier rest undo reverts machine + safe Z (S10) |
| a_compound_edit_of_drawing_and_operations_is_one_step_under_either_scope | delete shape + tabs + layer + op depth in one edit = one Kind::Both step; one undo/redo under both scopes |
| a_gesture_over_both_parts_is_one_mixed_step | continuous frames over drawing and rest -> one Both step (unclassified while open), labelled |
| a_gesture_open_during_a_view_change_or_selection_stays_open | act/hidden_ops/selection/sync_tools do not close an open gesture |
| a_tool_sync_inside_a_gesture_becomes_part_of_the_gesture_step | a sync during a drag is folded into the drag's step; undoing the drag undoes the sync (S11) |
| edit_versions_only_grow_and_steps_bump_them | edit/undo/redo/mark_dirty bump; mark_saved/clear_dirty do not |
| undo_labels_travel_and_a_mixed_drawing_undo_reports_its_label | next_label per scope; label moves to redo |
| every_edit_runs_the_load_fix_ups | `Document::edit` numbers id-0 shapes, repairs op refs, falls back `act` |

## tests/arch_settings.rs (kind change, inactive settings, presets, membership)
| test | behaviour pinned |
|---|---|
| the_kind_choices_switch_only_between_the_profile_sides | `OpKind::choices`: profiles offer the 3 sides, others only themselves (the GUI kind combo) |
| a_kind_change_keeps_every_other_setting_and_a_save_keeps_them_too | `p.kind = k` via Document::edit keeps every foreign-kind field; save/load keeps them; `opkind::shows` hides them |
| settings_of_other_kinds_do_not_reach_a_profiles_gcode | 15 groups of foreign settings (adaptive, troch, rest, flat*, tool2, fit, piece, relief*, hatch, lift, join, repeat, dwell, flute, custom2) on an Outside profile: G-code identical, singly and all at once |
| a_preset_captures_everything_but_the_projects_own_settings | capture drops tab_pts/piece/surf/pause/preset/layers, trims name, takes only used cutters; refuses blank names and Inlay/Plug/Relief/Photo/Flute |
| applying_a_preset_makes_a_new_named_operation_on_the_selection | apply: new op named after preset, preset link set, act/oid = new id, links selection only, reuses equal cutters; empty/unknown selection -> None |
| a_preset_cutter_whose_id_is_taken_by_another_cutter_comes_in_under_a_numbered_id | id collision -> `<id>-preset-1`, reused when equal, `-preset-2` for another differing cutter |
| a_preset_that_lacks_a_cutter_it_names_does_nothing | apply None / reapply false, project unchanged |
| reapplying_a_preset_keeps_the_projects_settings_and_name_and_puts_the_kind_back | reapply overwrites kind and settings, keeps name/tab_pts/piece/surf/pause/layers, re-links preset |
| preset_status_ignores_the_projects_own_settings_and_names_the_rest | project-owned fields ignored; `adaptive` reported; kind-only difference still `Matches` (S12) |
| a_new_operation_inherits_the_last_ones_settings_but_not_its_project_links | add_operation clears pause/preset/layers, inherits depth/tool/tabs AND tab_pts/piece/surf (S13); requested Inside -> keeps last profile side Outside (S14); returns previous op ids of the selection |
| removing_an_operation_directly_leaves_part_links_that_the_document_fix_up_removes | raw `remove_operation` leaves Part-shape links and Part tabs (S15); through Document they go; one undo restores all |
| the_active_operation_after_a_removal_is_the_previous_one_but_after_a_repair_the_first | remove_operation -> previous op; repair_refs -> first op (two different policies) |
| deleting_a_shape_through_the_document_drops_its_tabs_and_undo_brings_both_back | under both scopes |
| removing_a_layer_unlinks_operations_and_moves_shapes_and_undo_reverts_it_whole | remove_layer is a Both step; Drawing undo restores op.layers too |
| a_layer_that_does_not_exist_is_forgotten_on_load_and_a_later_layer_of_that_id_is_not_cut | **fixed (F5)**: stale op.layers / shape.lay / active_layer are forgotten on load; a reused layer id is not cut (S16) |
| edit_operation_shapes_replace_unlinks_part_shapes_outside_the_selection | Replace unlinks all unselected Part shapes and drops the op's Part tabs; act = op |
| a_part_defined_by_hand_round_trips_its_tabs_and_links | hand-built Part/instance/PartTabPt round-trip exactly |

## Characterization surprises (asserted as current behaviour, each marked in the code)
- S1 (arch_persistence:146) serde_json lacks `float_roundtrip`: first save/load of an in-memory float can move 1 ulp (ShapedRelief `rc` 10.799999999999999 -> 10.8). Loaded projects are then fixed points.
- S2 (:187) unknown keys (incl. `exported` present in many fixtures) are silently dropped on save: a newer file loses settings when saved by this version.
- S3 (:444) `oid` is not normalized on load (can sit below an op id in use); only the adders compensate.
- S4 (:532) `save_project` does not normalize; reserved ids stay out of files only because nothing saves an expansion.
- S5 (arch_ids:126,135) `ids::normalize` renumbers id slots without remapping `PartInstance.part`: a Part id colliding with a shape id makes load silently delete the Part and its instances.
- S6 (arch_ids:222) same for PartTabPt.s when a Part shape id collides with a top-level shape: the Part tab is silently dropped.
- S7 (arch_history:63,75) Scope::Drawing undo of a Kind::Both step overwrites the whole rest, reverting later Project-only steps; undoing the stale Project step afterwards revives the rest of the undone step.
- S8 (arch_history:119) fix-up after an undo is not journaled: a drawing undo/redo cycle permanently loses a tab added by a later Project step.
- S9 (arch_history:213,237) dirty = "any change since mark_saved"; undo/redo always set it even when back at the saved data (`saved_data` exists but is not compared).
- S10 (arch_history:260,303) sync_tools/sync_machine record no step, but an undo/redo of an earlier rest step snapshots them away/back.
- S11 (arch_history:416) a sync during an open gesture is folded into the gesture's undo step (turns it into Kind::Both).
- S12 (arch_settings:445) preset `status` never reports a kind difference (`changes::changed_settings` lists no `type`) though `reapply` changes kind back.
- S13 (arch_settings:477) `add_operation` inherits the last op's `tab_pts`, `piece` and `surf` (tabs then emptied by the next fix-up; piece/surf stay).
- S14 (arch_settings:465) `add_operation(.., Inside/Online)` ignores the requested side when the last op is a profile; GUI callers set the side afterwards (gui/src/boxgen.rs:56-58, gui/src/nest.rs:279-280).
- S15 (arch_settings:503) `shapes::remove_operation` alone leaves Part-shape links and Part tabs; correctness depends on Document's fix-up; it and `repair_refs` pick different fallback `act`.
- S16 (arch_settings:614) nothing repairs layer references on load; a stale `op.p.layers` id is later matched by a new layer from `add_layer` (max+1) and silently starts cutting it.
Not a surprise (predicted otherwise, asserted clean): foreign-kind settings on a profile do not change its G-code.

## Gaps (not tested, with reason)
- Gesture cancellation: Document has no cancel API (src/document.rs); the only "cancel" is a gesture that returns to its start (already covered by src/document.rs unit test `a_drag_away_and_back_leaves_no_step_keeps_redo_and_restores_the_flag`). Scratch/preview restore covered by existing unit tests.
- GUI kind change / card follow-ups (`opkind::on_change` per setting row) beyond `p.kind = k`: the kind combo lives in gui/src/panels/project/cards/mod.rs:225-242 (GUI-only); core only tested via the same assignment.
- Preset persistence (preset library file) and `op_presets` storage location: GUI-side, not in core API.
- Part edit sessions (`Document::session`/`follow`, `parts::edit_session/commit_session`): not in the brief's list; untested here.
- History cap of 60 through Document and label wording of `changes::label`: already covered by src/history.rs unit tests; not duplicated.
- Atomic file writing/locks (`persist::write_atomic*`, `try_lock_file`): covered by src/persist.rs unit tests and tests/persist_lint.rs; project file I/O itself goes through the GUI (no core `save_to_path`), so only the string boundary is pinned.
- Nothing needed was non-public; no visibility gap recorded.
