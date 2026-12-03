// OS20 Workbench entry point. VS Code only loads JavaScript, so this file
// wires commands, deep links and the status bar to the Rust helper and
// nothing else. Add OS20 features in Rust (crates/os20-app), not here.
import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import * as vscode from 'vscode';
import { bundledBinary, Sidecar, SidecarError } from './sidecar';

type Status = {
	user: { email?: string } | null;
	entitled: boolean;
	licence: { subscriptions: { plan: string; interval: string; validUntil: number }[] } | null;
	machine: { state: { machine_identity: string; status: string } } | null;
	deviceSki: string;
};

let sidecar: Sidecar | undefined;
let statusItem: vscode.StatusBarItem;

export async function activate(context: vscode.ExtensionContext): Promise<void> {
	const output = vscode.window.createOutputChannel('OS20');
	const cfg = vscode.workspace.getConfiguration('os20');
	const stateDir = context.globalStorageUri.fsPath;
	mkdirSync(stateDir, { recursive: true });

	const deepLink = async (path: string) =>
		(
			await vscode.env.asExternalUri(
				vscode.Uri.parse(`${vscode.env.uriScheme}://${context.extension.id}/${path}`),
			)
		).toString(true);

	const keyFile =
		cfg.get<string>('licencePublicKeyFile') || join(context.extensionPath, 'assets', 'licence-public.pem');
	const binary = cfg.get<string>('sidecarPath') || bundledBinary(context.extensionPath);
	sidecar = new Sidecar(
		binary,
		[
			'--billing-url', cfg.get<string>('billingUrl') ?? 'https://os20-billing.t.2key.app',
			'--state-dir', stateDir,
			'--licence-key-file', keyFile,
			'--licence-return-uri', await deepLink('license'),
			'--auth-return-uri', await deepLink('auth'),
		],
		(line) => output.appendLine(line),
	);
	const helper = sidecar;

	statusItem = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left);
	statusItem.command = 'os20.status';
	context.subscriptions.push(statusItem, output, { dispose: () => helper.dispose() });

	const refresh = async (): Promise<Status | undefined> => {
		try {
			const s = await helper.call<Status>('status');
			statusItem.text = s.user
				? `$(account) OS20 ${s.entitled ? '$(pass-filled)' : '$(lock)'}`
				: '$(account) OS20: Sign in';
			statusItem.tooltip = s.user
				? `${s.user.email} — ${s.entitled ? 'licensed' : 'no licence on this device'}`
				: 'Sign in to OS20';
			statusItem.show();
			return s;
		} catch (e) {
			report(e);
		}
	};

	const run = (fn: () => Promise<unknown>) => async () => {
		try {
			await fn();
		} catch (e) {
			report(e);
		}
		await refresh();
	};

	const command = (id: string, fn: () => Promise<unknown>) =>
		context.subscriptions.push(vscode.commands.registerCommand(id, run(fn)));

	command('os20.status', async () => {
		const s = await helper.call<Status>('status');
		output.clear();
		output.appendLine(JSON.stringify(s, null, 2));
		output.show(true);
	});

	command('os20.signIn', async () => {
		const how = await vscode.window.showQuickPick(['Browser', 'Email and password (test billing)'], {
			title: 'Sign in to OS20',
		});
		if (how === 'Browser') {
			const { url } = await helper.call<{ url: string }>('auth.socialStart', {
				provider: cfg.get<string>('signInProvider') ?? 'google',
			});
			await vscode.env.openExternal(vscode.Uri.parse(url, true));
		} else if (how) {
			const email = await vscode.window.showInputBox({ prompt: 'Email' });
			const password = email && (await vscode.window.showInputBox({ prompt: 'Password', password: true }));
			if (!email || !password) return;
			const user = await helper.call<{ email: string }>('auth.signInEmail', { email, password });
			vscode.window.showInformationMessage(`Signed in to OS20 as ${user.email}`);
		}
	});

	command('os20.signOut', () => helper.call('auth.signOut'));

	command('os20.getLicence', async () => {
		const { url } = await helper.call<{ url: string }>('licence.linkUrl', {
			deviceName: vscode.env.machineId.slice(0, 8),
		});
		await vscode.env.openExternal(vscode.Uri.parse(url, true));
		vscode.window.showInformationMessage('Finish in the browser; the licence comes back here.');
	});

	command('os20.pasteLicence', async () => {
		const licences = await vscode.window.showInputBox({ prompt: 'Paste the licence from the OS20 portal' });
		if (licences) await helper.call('licence.accept', { licences });
	});

	command('os20.registerMachine', async () => {
		const org = await vscode.window.showInputBox({ prompt: 'Organization domain (e.g. acme.com)' });
		const name = org && (await vscode.window.showInputBox({ prompt: 'Machine name', value: 'workbench' }));
		if (!org || !name) return;
		const state = await helper.call<{ machine_identity: string }>('machine.register', { org, name });
		vscode.window.showInformationMessage(
			`Requested ${state.machine_identity}. The organization owner must approve it.`,
		);
	});

	command('os20.refreshMachine', async () => {
		const state = await helper.call<{ status: string }>('machine.refresh');
		vscode.window.showInformationMessage(`Machine enrollment: ${state.status}`);
	});

	command('os20.checkPermission', async () => {
		const action = await vscode.window.showInputBox({ prompt: 'Action (e.g. package.publish)' });
		const resource = action && (await vscode.window.showInputBox({ prompt: 'Resource JSON', value: '{}' }));
		if (!action || resource === undefined) return;
		const out = await helper.call<{ allowed: boolean; code?: string }>('authz.check', {
			action,
			resource: JSON.parse(resource || '{}'),
		});
		vscode.window.showInformationMessage(out.allowed ? `${action}: allowed` : `${action}: denied (${out.code})`);
	});

	command('os20.hello', async () => {
		const out = await helper.call<{ message: string }>('app.run', { id: 'os20.hello' });
		vscode.window.showInformationMessage(out.message);
	});

	// vscode://2key.os20-workbench/auth?cookie=…  and  …/license?link=…&licenses=…
	context.subscriptions.push(
		vscode.window.registerUriHandler({
			handleUri: (uri) =>
				run(async () => {
					if (uri.path === '/auth') {
						const user = await helper.call<{ email: string }>('auth.complete', { query: uri.query });
						vscode.window.showInformationMessage(`Signed in to OS20 as ${user.email}`);
					} else if (uri.path === '/license') {
						await helper.call('licence.accept', { query: uri.query });
						vscode.window.showInformationMessage('OS20 licence installed on this device.');
					}
				})(),
		}),
	);

	await refresh();
}

function report(e: unknown): void {
	const message = e instanceof SidecarError ? e.message : String(e);
	vscode.window.showErrorMessage(`OS20: ${message}`);
}

export function deactivate(): void {
	sidecar?.dispose();
}
