// Filters page JavaScript
// Handles filter list management

(function() {
    'use strict';

    // State
    const defaultLists = [
        { id: 'brave', name: 'Brave Filters', url: 'https://github.com/brave/brave-browser-lists/raw/master/brave-filter-list.txt', enabled: true, rules: 15000, lastUpdated: '2026-01-15', type: 'adblock', builtin: true },
        { id: 'easylist', name: 'EasyList', url: 'https://easylist.to/easylist/easylist.txt', enabled: true, rules: 75000, lastUpdated: '2026-01-14', type: 'adblock', builtin: true },
        { id: 'easyprivacy', name: 'EasyPrivacy', url: 'https://easylist.to/easylist/easyprivacy.txt', enabled: true, rules: 15000, lastUpdated: '2026-01-14', type: 'adblock', builtin: true },
        { id: 'ublock', name: 'uBlock Filters', url: 'https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters.txt', enabled: true, rules: 50000, lastUpdated: '2026-01-13', type: 'adblock', builtin: true },
        { id: 'ublock-badware', name: 'uBlock Badware', url: 'https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/badware.txt', enabled: true, rules: 5000, lastUpdated: '2026-01-13', type: 'adblock', builtin: true },
        { id: 'ublock-annoyances', name: 'uBlock Annoyances', url: 'https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/annoyances.txt', enabled: true, rules: 8000, lastUpdated: '2026-01-13', type: 'adblock', builtin: true },
        { id: 'easylist-cookie', name: 'EasyList Cookie', url: 'https://easylist.to/easylist/easylist-cookie.txt', enabled: true, rules: 3000, lastUpdated: '2026-01-12', type: 'adblock', builtin: true },
    ];

    let customLists = [];
    let filterListEl = null;
    let customFormEl = null;

    // Initialize on DOM ready
    document.addEventListener('DOMContentLoaded', () => {
        filterListEl = document.getElementById('filterList');
        customFormEl = document.getElementById('customForm');
        renderFilters();
    });

    function renderFilters() {
        if (!filterListEl) return;

        const allLists = [...defaultLists, ...customLists];
        filterListEl.innerHTML = allLists.map(list => `
            <div class="filter-item">
                <div class="filter-info">
                    <div class="filter-icon">📋</div>
                    <div class="filter-details">
                        <div class="filter-name">${escapeHtml(list.name)}${list.builtin ? ' <span style="font-size: 0.65rem; color: var(--accent);">Built-in</span>' : ''}</div>
                        <div class="filter-meta">
                            ${list.rules.toLocaleString()} rules • Updated ${list.lastUpdated}
                            ${!list.builtin ? ` • <a href="${escapeHtml(list.url)}" target="_blank" style="color: var(--accent);">Source</a>` : ''}
                        </div>
                    </div>
                </div>
                <div class="filter-status">
                    <span class="status-badge ${list.enabled ? 'status-enabled' : 'status-disabled'}">
                        ${list.enabled ? 'Enabled' : 'Disabled'}
                    </span>
                    <div class="filter-actions">
                        <label class="toggle">
                            <input type="checkbox" ${list.enabled ? 'checked' : ''} onchange="toggleFilter('${list.id}', this.checked)">
                            <span class="toggle-slider"></span>
                        </label>
                        ${!list.builtin ? `
                            <button class="icon-btn" title="Edit" onclick="editFilter('${list.id}')">
                                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                                    <path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"/>
                                    <path d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z"/>
                                </svg>
                            </button>
                            <button class="icon-btn" title="Remove" onclick="removeFilter('${list.id}')">
                                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                                    <line x1="18" y1="6" x2="6" y2="18"/>
                                    <line x1="6" y1="6" x2="18" y2="18"/>
                                </svg>
                            </button>
                        ` : ''}
                    </div>
                </div>
            </div>
        `).join('');
    }

    function escapeHtml(text) {
        const div = document.createElement('div');
        div.textContent = text;
        return div.innerHTML;
    }

    function toggleFilter(id, enabled) {
        const list = [...defaultLists, ...customLists].find(l => l.id === id);
        if (list) {
            list.enabled = enabled;
            renderFilters();
            // Send to adblock engine
            if (window.neu && window.neu.adblock) {
                // Would call adblock API
                console.log('Toggle filter:', id, enabled);
            }
        }
    }

    function showAddFilter() {
        const customForm = document.getElementById('customForm');
        if (customForm) customForm.classList.add('open');
    }

    function hideAddFilter() {
        const customForm = document.getElementById('customForm');
        if (customForm) {
            customForm.classList.remove('open');
            const nameInput = document.getElementById('filterName');
            const urlInput = document.getElementById('filterUrl');
            if (nameInput) nameInput.value = '';
            if (urlInput) urlInput.value = '';
        }
    }

    function addCustomFilter() {
        const nameInput = document.getElementById('filterName');
        const urlInput = document.getElementById('filterUrl');
        const typeSelect = document.getElementById('filterType');

        const name = nameInput?.value?.trim() || '';
        const url = urlInput?.value?.trim() || '';
        const type = typeSelect?.value || 'adblock';

        if (!name || !url) return;

        const id = 'custom-' + Date.now();
        customLists.push({ id, name, url, enabled: true, rules: 0, lastUpdated: new Date().toISOString().split('T')[0], type, builtin: false });
        hideAddFilter();
        renderFilters();

        // Send to adblock engine
        if (window.neu && window.neu.adblock) {
            console.log('Add custom filter:', { id, name, url, type });
        }
    }

    function editFilter(id) {
        console.log('Edit filter:', id);
    }

    function removeFilter(id) {
        if (confirm('Remove this filter list?')) {
            customLists = customLists.filter(l => l.id !== id);
            renderFilters();
        }
    }

    function updateAll() {
        console.log('Update all filter lists');
        if (window.neu && window.neu.adblock) {
            // Would trigger update via IPC
        }
    }

    // Expose for inline handlers
    window.toggleFilter = toggleFilter;
    window.showAddFilter = showAddFilter;
    window.hideAddFilter = hideAddFilter;
    window.addCustomFilter = addCustomFilter;
    window.editFilter = editFilter;
    window.removeFilter = removeFilter;
    window.updateAll = updateAll;
})();