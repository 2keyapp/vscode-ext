// Starts the Rust helper and talks line-delimited JSON-RPC to it. No logic
// lives here: every AuthN, licence and AuthZ decision is in Rust.
import { type ChildProcessWithoutNullStreams, spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { join } from 'node:path';
import * as readline from 'node:readline';

export class SidecarError extends Error {
	constructor(
		readonly code: string,
		message: string,
	) {
		super(message);
	}
}

type Pending = { resolve: (v: unknown) => void; reject: (e: Error) => void };

export function bundledBinary(extensionPath: string): string {
	const exe = process.platform === 'win32' ? 'os20-sidecar.exe' : 'os20-sidecar';
	return join(extensionPath, 'bin', `${process.platform}-${process.arch}`, exe);
}

export class Sidecar {
	private child: ChildProcessWithoutNullStreams;
	private nextId = 1;
	private pending = new Map<number, Pending>();

	constructor(binary: string, args: string[], log: (line: string) => void) {
		if (!existsSync(binary)) {
			throw new Error(`OS20 helper not found at ${binary}`);
		}
		this.child = spawn(binary, args, { stdio: 'pipe' });
		readline.createInterface({ input: this.child.stdout }).on('line', (line) => this.onLine(line));
		readline.createInterface({ input: this.child.stderr }).on('line', log);
		this.child.on('exit', (code) => {
			for (const p of this.pending.values()) {
				p.reject(new SidecarError('HELPER_EXITED', `OS20 helper exited (${code})`));
			}
			this.pending.clear();
		});
	}

	call<T = unknown>(method: string, params: Record<string, unknown> = {}): Promise<T> {
		const id = this.nextId++;
		return new Promise<T>((resolve, reject) => {
			this.pending.set(id, { resolve: resolve as (v: unknown) => void, reject });
			this.child.stdin.write(`${JSON.stringify({ id, method, params })}\n`);
		});
	}

	dispose(): void {
		this.child.kill();
	}

	private onLine(line: string): void {
		let msg: { id: number; result?: unknown; error?: { code: string; message: string } };
		try {
			msg = JSON.parse(line);
		} catch {
			return;
		}
		const p = this.pending.get(msg.id);
		if (!p) return;
		this.pending.delete(msg.id);
		if (msg.error) p.reject(new SidecarError(msg.error.code, msg.error.message));
		else p.resolve(msg.result);
	}
}
