<script lang="ts">
	import SignInForm from '#lib/features/account/SignInForm.svelte';

	let { data } = $props();
</script>

<!-- A full load, so that nothing of someone else is left in memory. -->
<SignInForm
	start={data.create ? 'create' : 'sign-in'}
	google={data.google}
	github={data.github}
	emailPassword={data.emailPassword}
	emailCode={data.emailCode}
	maintenance={data.maintenance}
	problem={data.problem}
	ondone={() => location.assign('/home')}
/>
