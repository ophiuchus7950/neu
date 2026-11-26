// Shields panel JavaScript
// Handles site-specific adblock controls

(function() {
    'use strict';

    // State
    let currentSite = '';
    let currentStats = {};

    // Initialize on DOM ready
    document.addEventListener('DOMContentLoaded', () => {
        initSite();
        initToggles();
        loadStats();
        setInterval(loadStats, 10000);
    });

    function initSite() {
        const urlParams = new URLSearchParams(window.location.search);
        currentSite = urlParams.get('site') || '';
        const siteUrlEl = document.getElementById('siteUrl');
        if (siteUrlEl) {
            siteUrlEl.textContent = currentSite || 'example.com';
        }
    }

    function initToggles() {
        document.querySelectorAll('.toggle input[type="checkbox"]').forEach(toggle => {
            toggle.addEventListener('change', (e) => {
                const setting = e.target.id.replace('toggle', '').toLowerCase();
                const enabled = e.target.checked;
                toggleSetting(setting, enabled);
            });
        });
    }

    async function loadStats() {
        try {
            if (window.neu && window.neu.adblock) {
                const stats = await window.neu.adblock.getStats();
                updateStats(stats);
            }

            // Also get site-specific filters
            if (window.neu && window.neu.adblock && currentSite) {
                const filters = await window.neu.adblock.getFiltersForUrl('https://' + currentSite);
                updateFilterCounts(filters);
            }
        } catch (e) {
            console.warn('Failed to load shields stats:', e);
        }
    }

    function updateStats(stats) {
        const elements = {
            blocked: document.getElementById('statBlocked'),
            trackers: document.getElementById('statTrackers'),
        };

        if (elements.blocked) elements.blocked.textContent = stats.requestsBlocked.toLocaleString();
        if (elements.trackers) elements.trackers.textContent = stats.redirectRulesMatched.toLocaleString();
    }

    function updateFilterCounts(filters) {
        const cosmetic = filters.cosmeticFilters || [];
        const scriptlets = filters.scriptlets || [];

        updateCount('countAdblock', cosmetic.filter(f => !f.is_exception).length);
        updateCount('countTrackers', scriptlets.length);
        updateCount('countCookies', 0); // Would need cookie-specific data
        updateCount('countFingerprinting', scriptlets.filter(s => s.name.includes('fingerprint')).length);
        updateCount('countCosmetic', cosmetic.length);
        updateCount('countScripts', scriptlets.length);
        updateCount('countFingerprinting', scriptlets.filter(s => s.name.includes('fingerprint')).length);
    }

    function updateCount(id, count) {
        const el = document.getElementById(id);
        if (el) el.textContent = count;
    }

    async function toggleSetting(name, enabled) {
        try {
            if (window.neu && window.neu.adblock) {
                // Would call adblock API to toggle setting
                console.log('Toggle setting:', name, enabled);
            }
        } catch (e) {
            console.warn('Failed to toggle setting:', e);
        }
    }

    function openSettings() {
        if (window.neu && window.neu.tab) {
            window.neu.tab.navigate('neu://settings?section=adblock');
        }
    }

    function viewReport() {
        if (window.neu && window.neu.tab) {
            window.neu.tab.navigate('neu-adblock://report?site=' + encodeURIComponent(currentSite));
        }
    }

    function closePanel() {
        window.close();
    }

    // Expose for debugging
    window.__NEU_SHIELDS__ = {
        loadStats,
        toggleSetting,
    };

})();