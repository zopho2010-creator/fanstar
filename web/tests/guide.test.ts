import assert from 'node:assert/strict';
import {describe, it} from 'node:test';
import type {Api, Bot, Harness, Machine, SharedMachine} from '@/protocol';
import {addedPath, firstPath, isOpen, pastOf, stepsOf, type Facts} from '@/pages/start/guide';

const bot = (more: Partial<Bot> = {}) => ({id: 'b_1', deleted: false, archived: false, machine_id: 'm_1', harness: 'one', ...more}) as Bot;
const program = (more: Partial<Harness> = {}) => ({id: 'one', name: 'One', state: 'ready', ...more}) as Harness;
const machine = (more: Partial<Machine> = {}) => ({id: 'm_1', online: true, removed: false, harnesses: [program()], ...more}) as Machine;
const api = (more: Partial<Api> = {}) => ({id: 'a_1', removed: false, enabled: true, chosen: null, models: [{id: 'x', name: 'x'}], ...more}) as Api;
const none = {bots: {}, machines: {}, shared: {}, apis: {}};

describe('the guide for new users', () => {
  it('shows by itself only to who has no Bot, and stays once it has begun', () => {
    assert.equal(isOpen(undefined, false), true);
    assert.equal(isOpen(undefined, true), false);
    assert.equal(isOpen('open', true), true);
    for (const over of ['closed', 'done'] as const) assert.equal(isOpen(over, false), false);
  });
  it('asks for a way to run only when there is none', () => {
    assert.equal(firstPath(none), '/start');
    assert.equal(firstPath({...none, machines: {m_1: machine({harnesses: []})}}), '/start');
    assert.equal(firstPath({...none, machines: {m_1: machine({online: false})}}), '/start');
    assert.equal(firstPath({...none, machines: {m_1: machine()}, apis: {a_1: api()}}), '/start/program/m_1');
    assert.equal(firstPath({...none, apis: {a_1: api()}}), '/start/name?api=a_1');
    assert.equal(firstPath({...none, apis: {a_1: api({chosen: []})}}), '/start');
    assert.equal(firstPath({...none, shared: {m_2: {...machine({id: 'm_2'}), revoked: false} as unknown as SharedMachine}}), '/start/program/m_2');
  });
  it('goes on with the program once a computer is there, but only for a first Bot', () => {
    assert.equal(addedPath({bots: {}}, 'm_1'), '/start/program/m_1');
    assert.equal(addedPath({bots: {b_1: bot({deleted: true})}}, 'm_1'), '/start/program/m_1');
    assert.equal(addedPath({bots: {b_1: bot()}}, 'm_1'), '/me/machines/m_1');
  });
  it('finds what a program has from before, and the Bot that takes it', () => {
    const old = {m_1: machine({harnesses: [program(), program({id: 'two', history: true}), program({id: 'three', remembered: 4})]})};
    assert.equal(pastOf({bots: {}, machines: {m_1: machine()}}), null);
    assert.deepEqual(pastOf({bots: {}, machines: old}), {machine: 'm_1', harness: 'two', bot: null});
    assert.deepEqual(pastOf({bots: {b_1: bot({harness: 'three'})}, machines: old}), {machine: 'm_1', harness: 'three', bot: 'b_1'});
    assert.equal(pastOf({bots: {}, machines: {m_1: machine({harnesses: [program({history: true, state: 'signed_out'})]})}}), null);
  });
  it('asks only for what this person and this device can do', () => {
    const start: Facts = {bots: false, computers: false, past: false, brought: false, push: 'off', app: 'android'}, ids = (f: Partial<Facts>) => stepsOf({...start, ...f}).map(x => `${x.id}${x.done ? '+' : ''}`).join(' ');
    assert.equal(ids({}), 'computer bot push app');
    assert.equal(ids({bots: true}), 'computer bot+ push app');              // with a model API there is nothing to bring
    assert.equal(ids({computers: true}), 'computer+ bot push app');
    assert.equal(ids({bots: true, computers: true, past: true}), 'computer+ bot+ past push app');
    assert.equal(ids({bots: true, computers: true, past: true, brought: true, push: 'on', app: 'here'}), 'computer+ bot+ past+ push+ app+');
    assert.equal(ids({push: 'missing', app: 'iphone'}), 'computer bot app');  // Safari has notices only from the home screen
    assert.equal(ids({push: 'missing', app: null}), 'computer bot');
  });
});
