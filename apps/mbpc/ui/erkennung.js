// SPDX-License-Identifier: GPL-3.0-only
// Fähigkeitserkennung aus GET /api/status, als reine Funktion (Tests: tests/erkennung.test.js).
//   1.4.x: service "mdp-modbus-proxy", kein produkt
//   1.5.x: service "mbp-modbus-proxy", kein produkt
//   2.x:   service "mbp-modbus-proxy", produkt = { version: "2.0.0", pro: true|false, ... }
(function (g) {
  'use strict';

  /** @returns {{mbp: boolean, variante: string|null, version: string|null, pro: boolean}} */
  function erkennen(status) {
    const s = status && typeof status === 'object' ? status : {};
    const mbp = typeof s.service === 'string' && s.service.endsWith('-modbus-proxy');
    if (!mbp) return { mbp: false, variante: null, version: null, pro: false };
    const p = s.produkt && typeof s.produkt === 'object' ? s.produkt : null;
    if (!p) return { mbp: true, variante: '1.x', version: null, pro: false };
    const version = typeof p.version === 'string' && p.version ? p.version : null;
    const haupt = version ? parseInt(version, 10) : NaN;
    return { mbp: true, variante: `${Number.isNaN(haupt) ? 2 : haupt}.x`, version, pro: p.pro === true };
  }

  if (typeof module === 'object' && module.exports) module.exports = { erkennen };
  else g.MbpcErkennung = { erkennen };
})(this);
