// Report page JavaScript
// Handles adblock report rendering

(function() {
    'use strict';

    // State
    let currentSite = '';

    // Initialize on DOM ready
    document.addEventListener('DOMContentLoaded', () => {
        initSite();
        loadReport();
    });

    function initSite() {
        const urlParams = new URLSearchParams(window.location.search);
        currentSite = new URLSearchParams(window.location.search).get('site') || 'example.com';
        const badge = document.getElementById('siteBadge');
        if (badge) badge.textContent = currentSite;
    }

    async function loadReport() {
        try {
            if (window.neu && window.neu.adblock) {
                const filters = await window.neu.adblock.getFiltersForUrl(
                    currentSite.includes('://') ? currentSite : 'https://' + currentSite);
                const stats = await window.neu.adblock.getStats();
                renderReport(filters, stats);
            }
        } catch (e) {
            console.warn('Failed to load report:', e);
        }
    }

    function renderReport(filters, stats) {
        const cosmeticSelectors = filters.cosmeticSelectors || [];
        const blocked = stats.requestsBlocked || 0;
        const checked = stats.checked || 0;

        // Update stats
        updateStat('statBlocked', blocked);
        updateStat('statAllowed', Math.max(0, checked - blocked));
        updateStat('statCosmetic', cosmeticSelectors.length);
        updateStat('statScriptlets', filters.scriptletCount || 0);
        updateStat('statRedirects', stats.redirectRulesMatched || 0);
        updateStat('statTotal', checked);

        // Render cosmetic filters table; the blocked/redirect/scriptlet
        // tables keep their empty states (no per-request log in the API)
        renderCosmeticTable(cosmeticSelectors);
    }

    function updateStat(id, value) {
        const el = document.getElementById(id);
        if (el) el.textContent = value.toLocaleString();
    }

    function renderCosmeticTable(selectors) {
        const body = document.getElementById('cosmeticBody');
        if (!body) return;

        if (selectors.length === 0) {
            body.innerHTML = '<tr><td colspan="4" class="empty-state"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" style="width: 48px; height: 48px; margin-bottom: 12px; opacity: 0.5;"><circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/></svg><p>No cosmetic filters applied</p></td></tr>';
            return;
        }

        body.innerHTML = selectors.map(selector => `
            <tr>
                <td>${escapeHtml(selector)}</td>
                <td><span class="filter-type type-cosmetic">Hide</span></td>
                <td>Filter List</td>
                <td>--</td>
            </tr>
        `).join('');
    }

    function escapeHtml(text) {
        const div = document.createElement('div');
        div.textContent = text;
        return div.innerHTML;
    }
})();
