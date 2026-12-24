// SPDX-License-Identifier: GPL-3.0-only
// Desktop-Start (Vorschau auf dem Rechner); auf Android und iOS startet die App über `run` (mobile_entry_point).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    mbpc_lib::run();
}
