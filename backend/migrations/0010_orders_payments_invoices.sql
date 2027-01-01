CREATE TABLE orders (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_number TEXT NOT NULL,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    idempotency_key TEXT NOT NULL,
    status TEXT NOT NULL,
    currency TEXT NOT NULL DEFAULT 'INR',

    shipping_recipient_name TEXT NOT NULL,
    shipping_phone TEXT NOT NULL,
    shipping_line1 TEXT NOT NULL,
    shipping_line2 TEXT,
    shipping_landmark TEXT,
    shipping_city TEXT NOT NULL,
    shipping_state TEXT NOT NULL,
    shipping_state_code TEXT NOT NULL,
    shipping_pincode TEXT NOT NULL,

    seller_legal_name TEXT NOT NULL,
    seller_gstin TEXT,
    seller_address TEXT NOT NULL,
    seller_state_name TEXT NOT NULL,
    seller_state_code TEXT NOT NULL,
    place_of_supply_code TEXT NOT NULL,
    supply_type TEXT NOT NULL,

    shipping_zone_code TEXT NOT NULL,
    shipping_zone_name TEXT NOT NULL,
    origin_pincode TEXT NOT NULL,
    billable_weight_grams BIGINT NOT NULL,
    delivery_days_min INT NOT NULL,
    delivery_days_max INT NOT NULL,
    has_custom_items BOOLEAN NOT NULL DEFAULT FALSE,
    custom_tailoring_days_min INT,
    custom_tailoring_days_max INT,

    subtotal_paise BIGINT NOT NULL,
    discount_paise BIGINT NOT NULL DEFAULT 0,
    shipping_paise BIGINT NOT NULL,
    shipping_taxable_paise BIGINT NOT NULL DEFAULT 0,
    shipping_gst_paise BIGINT NOT NULL DEFAULT 0,
    taxable_total_paise BIGINT NOT NULL,
    cgst_paise BIGINT NOT NULL DEFAULT 0,
    sgst_paise BIGINT NOT NULL DEFAULT 0,
    igst_paise BIGINT NOT NULL DEFAULT 0,
    total_gst_paise BIGINT NOT NULL,
    grand_total_paise BIGINT NOT NULL,

    tracking_carrier TEXT NOT NULL DEFAULT '',
    tracking_number TEXT NOT NULL DEFAULT '',
    tracking_url TEXT NOT NULL DEFAULT '',
    cancel_reason TEXT NOT NULL DEFAULT '',
    expires_at TIMESTAMPTZ NOT NULL,
    paid_at TIMESTAMPTZ,
    shipped_at TIMESTAMPTZ,
    delivered_at TIMESTAMPTZ,
    expired_at TIMESTAMPTZ,
    cancelled_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT orders_order_number_chk CHECK (order_number ~ '^RBS-[0-9]{8}-[A-Z0-9]{6,10}$'),
    CONSTRAINT orders_idempotency_key_chk CHECK (
        BTRIM(idempotency_key) <> ''
        AND idempotency_key = BTRIM(idempotency_key)
        AND char_length(idempotency_key) <= 128
    ),
    CONSTRAINT orders_status_chk CHECK (
        status IN ('pending', 'paid', 'processing', 'shipped', 'delivered', 'expired', 'cancelled')
    ),
    CONSTRAINT orders_currency_chk CHECK (currency = 'INR'),
    CONSTRAINT orders_state_codes_chk CHECK (
        shipping_state_code ~ '^[0-9]{2}$'
        AND seller_state_code ~ '^[0-9]{2}$'
        AND place_of_supply_code ~ '^[0-9]{2}$'
    ),
    CONSTRAINT orders_supply_type_chk CHECK (supply_type IN ('intra_state', 'inter_state')),
    CONSTRAINT orders_pincodes_chk CHECK (
        shipping_pincode ~ '^[1-9][0-9]{5}$'
        AND origin_pincode ~ '^[1-9][0-9]{5}$'
    ),
    CONSTRAINT orders_amounts_chk CHECK (
        subtotal_paise > 0
        AND discount_paise >= 0
        AND shipping_paise >= 0
        AND shipping_taxable_paise >= 0
        AND shipping_gst_paise >= 0
        AND taxable_total_paise >= 0
        AND cgst_paise >= 0
        AND sgst_paise >= 0
        AND igst_paise >= 0
        AND total_gst_paise >= 0
        AND grand_total_paise > 0
        AND grand_total_paise = subtotal_paise - discount_paise + shipping_paise
        AND total_gst_paise = cgst_paise + sgst_paise + igst_paise
        AND grand_total_paise = taxable_total_paise + total_gst_paise
    ),
    CONSTRAINT orders_weight_days_chk CHECK (
        billable_weight_grams > 0
        AND delivery_days_min >= 1
        AND delivery_days_max >= delivery_days_min
    )
);

CREATE UNIQUE INDEX orders_order_number_uq ON orders (order_number);
CREATE UNIQUE INDEX orders_user_idempotency_uq ON orders (user_id, idempotency_key);
CREATE INDEX orders_user_created_idx ON orders (user_id, created_at DESC, id DESC);
CREATE INDEX orders_pending_expires_idx ON orders (expires_at) WHERE status = 'pending';

CREATE TABLE order_items (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_id UUID NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    product_id UUID REFERENCES products(id) ON DELETE SET NULL,
    variant_id UUID REFERENCES product_variants(id) ON DELETE SET NULL,
    product_title TEXT NOT NULL,
    product_slug TEXT NOT NULL,
    sku TEXT NOT NULL,
    color_name TEXT NOT NULL,
    size_code TEXT NOT NULL,
    hsn_code TEXT NOT NULL,
    generic_name TEXT NOT NULL,
    net_quantity SMALLINT NOT NULL,
    material TEXT NOT NULL,
    care_instructions TEXT NOT NULL,
    country_of_origin TEXT NOT NULL,
    manufacturer_details TEXT NOT NULL,
    consumer_care_contact TEXT NOT NULL,
    manufacture_month_year TEXT NOT NULL,
    quantity INT NOT NULL,
    is_custom_size BOOLEAN NOT NULL DEFAULT FALSE,
    custom_measurements JSONB,
    custom_note TEXT NOT NULL DEFAULT '',
    unit_inclusive_paise BIGINT NOT NULL,
    line_inclusive_paise BIGINT NOT NULL,
    taxable_value_paise BIGINT NOT NULL,
    gst_rate_bps INT NOT NULL,
    cgst_paise BIGINT NOT NULL DEFAULT 0,
    sgst_paise BIGINT NOT NULL DEFAULT 0,
    igst_paise BIGINT NOT NULL DEFAULT 0,
    total_gst_paise BIGINT NOT NULL,
    surcharge_separate_taxable_paise BIGINT NOT NULL DEFAULT 0,
    surcharge_separate_gst_paise BIGINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT order_items_quantity_chk CHECK (quantity >= 1 AND quantity <= 10),
    CONSTRAINT order_items_amounts_chk CHECK (
        unit_inclusive_paise > 0
        AND line_inclusive_paise = unit_inclusive_paise * quantity
        AND taxable_value_paise >= 0
        AND gst_rate_bps >= 0
        AND cgst_paise >= 0
        AND sgst_paise >= 0
        AND igst_paise >= 0
        AND total_gst_paise = cgst_paise + sgst_paise + igst_paise
        AND line_inclusive_paise = taxable_value_paise + total_gst_paise
    ),
    CONSTRAINT order_items_custom_chk CHECK (
        (is_custom_size = FALSE AND custom_measurements IS NULL)
        OR (is_custom_size = TRUE AND custom_measurements IS NOT NULL)
    )
);

CREATE INDEX order_items_order_idx ON order_items (order_id);

CREATE TABLE stock_reservations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_id UUID NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    variant_id UUID NOT NULL REFERENCES product_variants(id) ON DELETE RESTRICT,
    quantity INT NOT NULL,
    status TEXT NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT stock_reservations_qty_chk CHECK (quantity >= 1 AND quantity <= 10),
    CONSTRAINT stock_reservations_status_chk CHECK (
        status IN ('active', 'committed', 'released', 'expired')
    )
);

CREATE UNIQUE INDEX stock_reservations_order_variant_uq ON stock_reservations (order_id, variant_id);
CREATE INDEX stock_reservations_active_expires_idx ON stock_reservations (expires_at) WHERE status = 'active';

CREATE TABLE payments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_id UUID NOT NULL REFERENCES orders(id) ON DELETE RESTRICT,
    gateway TEXT NOT NULL DEFAULT 'razorpay',
    razorpay_order_id TEXT NOT NULL,
    razorpay_payment_id TEXT,
    amount_paise BIGINT NOT NULL,
    currency TEXT NOT NULL DEFAULT 'INR',
    status TEXT NOT NULL,
    method TEXT NOT NULL DEFAULT '',
    signature_verified BOOLEAN NOT NULL DEFAULT FALSE,
    failure_reason TEXT NOT NULL DEFAULT '',
    captured_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT payments_gateway_chk CHECK (gateway = 'razorpay'),
    CONSTRAINT payments_currency_chk CHECK (currency = 'INR'),
    CONSTRAINT payments_amount_chk CHECK (amount_paise > 0),
    CONSTRAINT payments_rzp_order_chk CHECK (
        BTRIM(razorpay_order_id) <> '' AND razorpay_order_id = BTRIM(razorpay_order_id)
    ),
    CONSTRAINT payments_status_chk CHECK (
        status IN ('created', 'authorized', 'captured', 'failed', 'refund_required', 'refunded')
    )
);

CREATE INDEX payments_pending_rzp_order_idx ON payments (razorpay_order_id);
CREATE UNIQUE INDEX payments_pending_rzp_order_uq
    ON payments (razorpay_order_id)
    WHERE razorpay_payment_id IS NULL;
CREATE UNIQUE INDEX payments_rzp_payment_id_uq
    ON payments (razorpay_payment_id)
    WHERE razorpay_payment_id IS NOT NULL;
CREATE INDEX payments_order_idx ON payments (order_id, created_at DESC);

CREATE TABLE refunds (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    internal_refund_key TEXT NOT NULL,
    order_id UUID NOT NULL REFERENCES orders(id) ON DELETE RESTRICT,
    payment_id UUID NOT NULL REFERENCES payments(id) ON DELETE RESTRICT,
    razorpay_refund_id TEXT,
    amount_paise BIGINT NOT NULL,
    currency TEXT NOT NULL DEFAULT 'INR',
    reason TEXT NOT NULL,
    status TEXT NOT NULL,
    failure_reason TEXT NOT NULL DEFAULT '',
    processed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT refunds_amount_chk CHECK (amount_paise > 0),
    CONSTRAINT refunds_currency_chk CHECK (currency = 'INR'),
    CONSTRAINT refunds_status_chk CHECK (status IN ('pending', 'processed', 'failed'))
);

CREATE UNIQUE INDEX refunds_internal_key_uq ON refunds (internal_refund_key);
CREATE UNIQUE INDEX refunds_rzp_refund_id_uq
    ON refunds (razorpay_refund_id)
    WHERE razorpay_refund_id IS NOT NULL;
CREATE INDEX refunds_order_idx ON refunds (order_id, created_at DESC);

CREATE TABLE webhook_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    provider TEXT NOT NULL DEFAULT 'razorpay',
    event_id TEXT NOT NULL,
    event_type TEXT NOT NULL,
    payload JSONB NOT NULL,
    signature_valid BOOLEAN NOT NULL,
    status TEXT NOT NULL,
    error_message TEXT NOT NULL DEFAULT '',
    received_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    processed_at TIMESTAMPTZ,

    CONSTRAINT webhook_events_provider_chk CHECK (provider = 'razorpay'),
    CONSTRAINT webhook_events_event_id_chk CHECK (
        BTRIM(event_id) <> '' AND event_id = BTRIM(event_id)
    ),
    CONSTRAINT webhook_events_status_chk CHECK (
        status IN ('queued', 'processed', 'ignored', 'failed')
    )
);

CREATE UNIQUE INDEX webhook_events_provider_event_uq ON webhook_events (provider, event_id);
CREATE INDEX webhook_events_status_received_idx ON webhook_events (status, received_at ASC);

CREATE TABLE invoice_counters (
    fy_code TEXT PRIMARY KEY,
    last_seq INT NOT NULL DEFAULT 0,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT invoice_counters_fy_chk CHECK (fy_code ~ '^[0-9]{4}$'),
    CONSTRAINT invoice_counters_seq_chk CHECK (last_seq >= 0)
);

CREATE TABLE invoices (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_id UUID NOT NULL REFERENCES orders(id) ON DELETE RESTRICT,
    fy_code TEXT NOT NULL,
    seq_number INT NOT NULL,
    invoice_number TEXT NOT NULL,
    issued_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    seller_legal_name TEXT NOT NULL,
    seller_gstin TEXT,
    seller_address TEXT NOT NULL,
    seller_state_name TEXT NOT NULL,
    seller_state_code TEXT NOT NULL,
    buyer_name TEXT NOT NULL,
    delivery_address_text TEXT NOT NULL,
    place_of_supply_code TEXT NOT NULL,
    supply_type TEXT NOT NULL,
    taxable_total_paise BIGINT NOT NULL,
    cgst_paise BIGINT NOT NULL,
    sgst_paise BIGINT NOT NULL,
    igst_paise BIGINT NOT NULL,
    total_gst_paise BIGINT NOT NULL,
    grand_total_paise BIGINT NOT NULL,
    line_items_snapshot JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT invoices_fy_chk CHECK (fy_code ~ '^[0-9]{4}$'),
    CONSTRAINT invoices_seq_positive_chk CHECK (seq_number > 0),
    CONSTRAINT invoices_number_len_chk CHECK (
        char_length(invoice_number) BETWEEN 1 AND 16
        AND BTRIM(invoice_number) = invoice_number
    ),
    CONSTRAINT invoices_totals_chk CHECK (
        taxable_total_paise >= 0
        AND cgst_paise >= 0
        AND sgst_paise >= 0
        AND igst_paise >= 0
        AND total_gst_paise = cgst_paise + sgst_paise + igst_paise
        AND grand_total_paise = taxable_total_paise + total_gst_paise
    )
);

CREATE UNIQUE INDEX invoices_order_id_uq ON invoices (order_id);
CREATE UNIQUE INDEX invoices_fy_seq_uq ON invoices (fy_code, seq_number);
CREATE UNIQUE INDEX invoices_number_uq ON invoices (invoice_number);
