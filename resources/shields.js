// Shields panel JavaScript
// Renders the per-site shields state and sends shields.set updates

(function() {
    'use strict';

    // State
    let state = null;

    function $(id) {
        return document.getElementById(id);
    }

    // Site host: prefer shields state, fall back to ?site= query parameter
    function siteHost() {
        if (state && state.site) return state.site;
        return new URLSearchParams(window.location.search).get('site') || '';
    }

    // Build a fetchable URL from a bare hostname
    function siteUrl() {
        const host = siteHost();
        if (!host) return '';
        return host.includes('://') ? host : 'https://' + host;
    }

    // Load and render the current shields state
    async function load() {
        if (!window.neu || !window.neu.shields) {
            $('statsLine').textContent = 'Shields unavailable';
            return;
        }
        try {
            render(await window.neu.shields.get());
        } catch (e) {
            console.warn('Failed to load shields state:', e);
            $('statsLine').textContent = 'Shields unavailable';
        }
    }

    function render(s) {
        state = s;
        const enabled = s.enabled === true;
        const aggressive = s.level === 'aggressive';

        $('siteUrl').textContent = siteHost() || 'unknown site';

        // Stats
        $('statBlocked').textContent = (s.blocked || 0).toLocaleString();
        $('statChecked').textContent = (s.checked || 0).toLocaleString();
        $('statsLine').textContent = s.checked > 0
            ? s.blocked + ' of ' + s.checked + ' requests blocked'
            : 'No requests checked on this page yet';

        // Master toggle + allowlist note
        const master = $('toggleShields');
        master.checked = enabled;
        $('allowlistNote').hidden = !s.allowlisted;

        // Level
        $('levelStandard').checked = !aggressive;
        $('levelAggressive').checked = aggressive;

        // Toggles: forced on (and disabled) when aggressive; everything
        // disabled while shields are down
        setToggle('toggleScripts', aggressive || s.blockScripts === true, enabled, aggressive);
        setToggle('toggleFingerprinting', aggressive || s.blockFingerprinting === true, enabled, aggressive);
        $('scriptsGroup').classList.toggle('forced', aggressive);
        $('fingerprintingGroup').classList.toggle('forced', aggressive);

        // Cosmetic filtering row only when the state carries the field
        const hasCosmetic = Object.prototype.hasOwnProperty.call(s, 'cosmetic');
        $('cosmeticGroup').hidden = !hasCosmetic;
        if (hasCosmetic) {
            setToggle('toggleCosmetic', s.cosmetic === true, enabled, false);
        }

        $('levelStandard').disabled = !enabled;
        $('levelAggressive').disabled = !enabled;

        // Decorative count of cosmetic rules matched for this site
        loadFilterCounts();
    }

    function setToggle(id, checked, enabled, forced) {
        const input = $(id);
        if (!input) return;
        input.checked = checked;
        input.disabled = !enabled || forced;
    }

    // Best-effort per-site rule counts (cosmetic selectors)
    async function loadFilterCounts() {
        const url = siteUrl();
        if (!url || !window.neu || !window.neu.adblock) return;
        try {
            const filters = await window.neu.adblock.getFiltersForUrl(url);
            updateCount('countCosmetic', (filters.cosmeticSelectors || []).length);
        } catch (e) {
            console.warn('Failed to load filter counts:', e);
        }
    }

    function updateCount(id, count) {
        const el = $(id);
        if (el) el.textContent = count > 0 ? count : '';
    }

    // Send a shields.set update and re-render from the returned state
    async function setField(field, value) {
        try {
            const result = await window.neu.shields.set(field, value);
            if (result && result.state) {
                render(result.state);
            } else {
                load();
            }
        } catch (e) {
            console.warn('Failed to set shields option:', field, e);
            load();
        }
    }

    // Initialize on DOM ready
    document.addEventListener('DOMContentLoaded', () => {
        $('toggleShields').addEventListener('change', (e) => setField('enabled', e.target.checked));
        $('levelStandard').addEventListener('change', () => setField('level', 'standard'));
        $('levelAggressive').addEventListener('change', () => setField('level', 'aggressive'));
        $('toggleScripts').addEventListener('change', (e) => setField('blockScripts', e.target.checked));
        $('toggleFingerprinting').addEventListener('change', (e) => setField('blockFingerprinting', e.target.checked));
        $('toggleCosmetic').addEventListener('change', (e) => setField('cosmetic', e.target.checked));
        load();
    });

    function openSettings() {
        if (window.neu && window.neu.tab) {
            window.neu.tab.navigate('neu://settings/?section=adblock');
        }
    }

    function viewReport() {
        if (window.neu && window.neu.tab) {
            window.neu.tab.navigate('neu://report/?site=' + encodeURIComponent(siteHost()));
        }
    }

    function closePanel() {
        window.close();
    }

    // Expose for inline handlers and debugging
    window.openSettings = openSettings;
    window.viewReport = viewReport;
    window.closePanel = closePanel;
    window.__NEU_SHIELDS__ = { load, setField };

})();
