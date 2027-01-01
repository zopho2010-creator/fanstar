import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {describe, it} from 'node:test';

const ROOT = path.resolve(import.meta.dirname, '../..');
const libRs = fs.readFileSync(path.join(ROOT, 'protocol/src/lib.rs'), 'utf8');
const kitRs = fs.readFileSync(path.join(ROOT, 'protocol/src/kit.rs'), 'utf8');
const tsProtocol = fs.readFileSync(path.join(ROOT, 'web/src/protocol.ts'), 'utf8');

function toSnake(name: string): string {
  return name.replace(/([a-z0-9])([A-Z])/g, '$1_$2').toLowerCase();
}

function rustEnumVariants(source: string, enumName: string): string[] {
  const match = new RegExp(`pub enum ${enumName}\\s*\\{([^}]+)\\}`).exec(source);
  assert.ok(match, `Rust enum ${enumName} not found`);
  const body = match[1].replace(/\/\/.*$/gm, '').replace(/#\[[^\]]*\]/g, '');
  const parts: string[] = [];
  let depth = 0;
  let cur = '';
  for (const ch of body) {
    if (ch === '<' || ch === '(' || ch === '{') depth++;
    else if (ch === '>' || ch === ')' || ch === '}') depth = Math.max(0, depth - 1);
    if (ch === ',' && depth === 0) {
      parts.push(cur);
      cur = '';
    } else {
      cur += ch;
    }
  }
  if (cur.trim()) parts.push(cur);
  return parts
    .map(part => part.trim())
    .filter(Boolean)
    .map(item => toSnake(item.split(/[\s{(]/)[0]));
}

function tsUnionValues(source: string, pattern: RegExp, label: string): string[] {
  const match = pattern.exec(source);
  assert.ok(match, `TypeScript union ${label} not found`);
  return [...match[1].matchAll(/'([^']+)'/g)].map(m => m[1]);
}

describe('protocol contract parity', () => {
  it('keeps RunState aligned between Rust and TypeScript', () => {
    const rust = rustEnumVariants(libRs, 'RunState');
    const ts = tsUnionValues(tsProtocol, /export type RunState\s*=\s*([^;]+);/, 'RunState');
    assert.deepEqual(ts, rust);
  });

  it('keeps Permission aligned between Rust and TypeScript', () => {
    const rust = rustEnumVariants(libRs, 'Permission');
    const ts = tsUnionValues(tsProtocol, /export type Permission\s*=\s*([^;]+);/, 'Permission');
    assert.deepEqual(ts, rust);
  });

  it('keeps StepStatus aligned between Rust and TypeScript', () => {
    const rust = rustEnumVariants(libRs, 'StepStatus');
    const ts = tsUnionValues(tsProtocol, /export interface StepBody\s*\{[^}]*status:\s*([^;]+);/, 'StepBody.status');
    assert.deepEqual(ts, rust);
  });

  it('keeps Source aligned between Rust and TypeScript', () => {
    const rust = rustEnumVariants(kitRs, 'Source');
    const ts = tsUnionValues(tsProtocol, /export type Source\s*=\s*([^;]+);/, 'Source');
    assert.deepEqual(ts, rust);
  });

  it('keeps ItemState aligned between Rust and TypeScript', () => {
    const rust = rustEnumVariants(kitRs, 'ItemState');
    const ts = tsUnionValues(tsProtocol, /export interface StockItem\s*\{[^}]*state:\s*([^;]+);/, 'StockItem.state');
    assert.deepEqual(ts, rust);
  });

  it('keeps Answer shapes aligned between Rust and TypeScript', () => {
    const rust = rustEnumVariants(libRs, 'Answer');
    assert.deepEqual(rust, ['option', 'values', 'decline']);
    assert.match(tsProtocol, /export type Answer\s*=\s*\{option:\s*string\}\s*\|\s*\{values:\s*Record<string,\s*unknown>\}\s*\|\s*'decline';/);
  });
});
