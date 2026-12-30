INSERT INTO roles (name, description) VALUES
    ('customer', 'Storefront shopper account'),
    ('staff', 'Operations staff with catalog, order, return, review, and grievance access'),
    ('admin', 'Full store administrator with user, role, tax, shipping, and audit access')
ON CONFLICT (name) DO NOTHING;

INSERT INTO permissions (code, description) VALUES
    ('profile:read', 'Read own profile and addresses'),
    ('profile:write', 'Update own profile and addresses'),
    ('orders:read_own', 'Read own orders and invoices'),
    ('orders:create', 'Create checkout orders'),
    ('returns:create_own', 'Submit return requests for own delivered orders'),
    ('admin:dashboard:read', 'View admin dashboard'),
    ('catalog:read', 'View draft and published catalog data'),
    ('catalog:write', 'Create and edit categories, products, variants, and media'),
    ('orders:read', 'View customer orders'),
    ('orders:write', 'Update order fulfilment statuses'),
    ('returns:read', 'View return requests'),
    ('returns:moderate', 'Approve or reject returns and restock decisions'),
    ('reviews:moderate', 'Moderate customer reviews and review media'),
    ('content:write', 'Edit journals, FAQs, and policy/content pages'),
    ('grievances:read', 'View customer grievance tickets'),
    ('grievances:write', 'Respond to and resolve grievance tickets'),
    ('shipping:read', 'View pincodes and shipping rate rules'),
    ('shipping:write', 'Edit pincodes and shipping rate rules'),
    ('tax:read', 'View GST tax rates'),
    ('tax:write', 'Edit GST tax rates'),
    ('users:read', 'View user accounts'),
    ('users:block', 'Block or unblock user accounts'),
    ('roles:manage', 'Assign or revoke user roles'),
    ('audit_log:read', 'View admin and security audit log')
ON CONFLICT (code) DO NOTHING;

-- Customer permissions
INSERT INTO role_permissions (role_id, permission_id)
SELECT r.id, p.id
FROM roles r
JOIN permissions p ON p.code IN (
    'profile:read',
    'profile:write',
    'orders:read_own',
    'orders:create',
    'returns:create_own'
)
WHERE r.name = 'customer'
ON CONFLICT DO NOTHING;

-- Staff permissions (self-service + daily operations, excluding user blocking, role admin, shipping/tax writes, audit log)
INSERT INTO role_permissions (role_id, permission_id)
SELECT r.id, p.id
FROM roles r
JOIN permissions p ON p.code IN (
    'profile:read',
    'profile:write',
    'orders:read_own',
    'orders:create',
    'returns:create_own',
    'admin:dashboard:read',
    'catalog:read',
    'catalog:write',
    'orders:read',
    'orders:write',
    'returns:read',
    'returns:moderate',
    'reviews:moderate',
    'content:write',
    'grievances:read',
    'grievances:write',
    'shipping:read',
    'tax:read'
)
WHERE r.name = 'staff'
ON CONFLICT DO NOTHING;

-- Admin permissions (all permissions)
INSERT INTO role_permissions (role_id, permission_id)
SELECT r.id, p.id
FROM roles r
CROSS JOIN permissions p
WHERE r.name = 'admin'
ON CONFLICT DO NOTHING;
