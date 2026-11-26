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
                const result = await window.neu.adblock.getFiltersForUrl('https://' + currentSite);
                renderReport(result);
            }
        } catch (e) {
            console.warn('Failed to load report:', e);
        }
    }

    function renderReport(data) {
        const cosmetic = data.cosmeticFilters || [];
        const scriptlets = data.scriptlets || [];

        // Update stats
        updateStat('statBlocked', cosmetic.length);
        updateStat('statAllowed', 0); // Would need separate data
        updateStat('statCosmetic', cosmetic.length);
        updateStat('statScriptlets', scriptlets.length);
        updateStat('statRedirects', 0);
        updateStat('statTotal', cosmetic.length + scriptlets.length);

        // Render tables
        renderBlockedTable(cosmetic);
        renderCosmeticTable(cosmetic);
        renderScriptletTable(scriptlets);
    }

    function updateStat(id, value) {
        const el = document.getElementById(id);
        if (el) el.textContent = value.toLocaleString();
    }

    function renderBlockedTable(items) {
        const body = document.getElementById('blockedBody');
        if (!body) return;

        if (items.length === 0) {
            body.innerHTML = '<tr><td colspan="4" class="empty-state"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" style="width: 48px; height: 48px; margin-bottom: 12px; opacity: 0.5;"><circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/></svg><p>No blocked requests recorded</p></td></tr>';
            return;
        }

        body.innerHTML = items.map(item => `
            <tr>
                <td><span class="filter-type type-${item.is_exception ? 'cosmetic' : 'network'}">${item.is_exception ? 'Exception' : 'Blocked'}</span></td>
                <td>${escapeHtml(item.selector || item.url || 'N/A')}</td>
                <td>Filter List</td>
                <td>${new Date().toLocaleTimeString()}</td>
            </tr>
        `).join('');
    }

    function renderCosmeticTable(items) {
        const body = document.getElementById('cosmeticBody');
        if (!body) return;

        if (items.length === 0) {
            body.innerHTML = '<tr><td colspan="4" class="empty-state"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" style="width: 48px; height: 48px; margin-bottom: 12px; opacity: 0.5;"><circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/></svg><p>No cosmetic filters applied</p></td></tr>';
            return;
        }

        body.innerHTML = items.map(item => `
            <tr>
                <td><span class="filter-type type-cosmetic">${item.is_exception ? 'Exception' : 'Hide'}</span></td>
                <td>${escapeHtml(item.selector)}</td>
                <td>Filter List</td>
                <td>${new Date().toLocaleTimeString()}</td>
            </tr>
        `).join('');
    }

    function renderScriptletTable(items) {
        const body = document.getElementById('scriptletBody');
        if (!body) return;

        if (items.length === 0) {
            body.innerHTML = '<tr><td colspan="4" class="empty-state"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" style="width: 48px; height: 48px; margin-bottom: 12px; opacity: 0.5;"><circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/></svg><p>No scriptlets injected</p></td></tr>';
            return;
        }

        body.innerHTML = items.map(item => `
            <tr>
                <td><span class="filter-type type-scriptlet">${escapeHtml(item.name)}</span></td>
                <td>${escapeHtml(item.args.join(', '))}</td>
                <td>Filter List</td>
                <td>${new Date().toLocaleTimeString()}</td>
            </tr>
        `).join('');
    }

    function escapeHtml(text) {
        const div = document.createElement('div');
        div.textContent = text;
        return div.innerHTML;
    }
})();