// SPDX-License-Identifier: GPL-3.0-only
// Aufruf: node --test apps/mbpc/tests
// Fixtures: einmalig per GET /api/status von MBP 1.5.5 und 2.0.0 geholt, reduziert auf service/produkt/uptime_s.
'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const { erkennen } = require('../ui/erkennung.js');
const v15 = require('./fixtures/status-1.5.json');
const v20 = require('./fixtures/status-2.0.json');

test('MBP 1.5.x: Variante 1.x ohne Version', () => {
  assert.deepEqual(erkennen(v15), { mbp: true, variante: '1.x', version: null, pro: false });
});

test('MBP 2.0: Variante 2.x mit Version und Pro', () => {
  assert.deepEqual(erkennen(v20), { mbp: true, variante: '2.x', version: '2.0.0', pro: true });
});

test('MBP 2.0 ohne Pro', () => {
  const s = { ...v20, produkt: { ...v20.produkt, pro: false } };
  assert.equal(erkennen(s).pro, false);
});

test('MBP 1.4.x hieß mdp-modbus-proxy', () => {
  assert.deepEqual(erkennen({ service: 'mdp-modbus-proxy' }), { mbp: true, variante: '1.x', version: null, pro: false });
});

test('kein MBP', () => {
  for (const s of [null, undefined, 'x', {}, { service: 'nginx' }, { service: 42 }]) {
    assert.equal(erkennen(s).mbp, false);
  }
});
