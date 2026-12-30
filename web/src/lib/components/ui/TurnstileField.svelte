<script lang="ts">
	interface TurnstileApi {
		render: (
			container: HTMLElement,
			options: {
				sitekey: string;
				callback: (token: string) => void;
				'expired-callback'?: () => void;
				'error-callback'?: () => void;
			}
		) => string;
		remove: (widgetId: string) => void;
	}

	interface Props {
		siteKey: string | null;
		resetCounter?: number;
	}

	let { siteKey, resetCounter = 0 }: Props = $props();
	let container: HTMLDivElement | undefined = $state();
	let token = $state('');

	$effect(() => {
		void resetCounter;
		if (!siteKey || !container) {
			token = '';
			return;
		}

		token = '';
		let cancelled = false;
		let widgetId: string | null = null;

		const mountWidget = () => {
			if (cancelled || !container || !siteKey) return;
			const win = window as Window & { turnstile?: TurnstileApi };
			if (!win.turnstile) return;
			widgetId = win.turnstile.render(container, {
				sitekey: siteKey,
				callback: (verifiedToken) => {
					token = verifiedToken;
				},
				'expired-callback': () => {
					token = '';
				},
				'error-callback': () => {
					token = '';
				}
			});
		};

		const existingWin = window as Window & { turnstile?: TurnstileApi };
		if (existingWin.turnstile) {
			mountWidget();
		} else {
			let script = document.querySelector<HTMLScriptElement>(
				'script[data-rabistha-turnstile="true"]'
			);
			if (!script) {
				script = document.createElement('script');
				script.src = 'https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit';
				script.async = true;
				script.defer = true;
				script.dataset.rabisthaTurnstile = 'true';
				document.head.appendChild(script);
			}
			script.addEventListener('load', mountWidget);
		}

		return () => {
			cancelled = true;
			const win = window as Window & { turnstile?: TurnstileApi };
			if (widgetId && win.turnstile) {
				win.turnstile.remove(widgetId);
			}
		};
	});
</script>

{#if siteKey}
	<div class="space-y-1.5">
		<div bind:this={container} class="min-h-16"></div>
		<input type="hidden" name="turnstile_token" value={token} />
	</div>
{:else}
	<input type="hidden" name="turnstile_token" value="dev-bypass-token" />
{/if}
