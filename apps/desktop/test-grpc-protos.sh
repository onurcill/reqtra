#!/bin/bash
# Creates sample proto files inside a collection for testing gRPC auto-discovery.
# Run this inside a collection directory (e.g., ~/api-branch-demo).
#
# Usage:
#   cd ~/api-branch-demo
#   bash test-grpc-protos.sh

set -e

COLL_DIR="${1:-.}"
PROTO_DIR="$COLL_DIR/schemas/proto"

echo "Creating sample .proto files in $PROTO_DIR..."
mkdir -p "$PROTO_DIR"

# ─── Payment Service ───
cat > "$PROTO_DIR/payment.proto" << 'PROTO'
syntax = "proto3";

package payment.v1;

service PaymentService {
  // Creates a new payment
  rpc CreatePayment(CreatePaymentRequest) returns (CreatePaymentResponse);

  // Gets a payment by ID
  rpc GetPayment(GetPaymentRequest) returns (Payment);

  // Lists payments for a customer
  rpc ListPayments(ListPaymentsRequest) returns (ListPaymentsResponse);

  // Streams payment status updates
  rpc WatchPayment(WatchPaymentRequest) returns (stream PaymentEvent);

  // Refunds a payment
  rpc RefundPayment(RefundPaymentRequest) returns (RefundResponse);
}

message CreatePaymentRequest {
  int64 amount = 1;
  string currency = 2;
  string customer_id = 3;
  string description = 4;
  map<string, string> metadata = 5;
}

message CreatePaymentResponse {
  Payment payment = 1;
}

message GetPaymentRequest {
  string payment_id = 1;
}

message ListPaymentsRequest {
  string customer_id = 1;
  int32 page_size = 2;
  string page_token = 3;
  PaymentStatus status_filter = 4;
}

message ListPaymentsResponse {
  repeated Payment payments = 1;
  string next_page_token = 2;
  int32 total_count = 3;
}

message WatchPaymentRequest {
  string payment_id = 1;
}

message PaymentEvent {
  string payment_id = 1;
  PaymentStatus old_status = 2;
  PaymentStatus new_status = 3;
  string timestamp = 4;
}

message RefundPaymentRequest {
  string payment_id = 1;
  int64 amount = 2;
  string reason = 3;
}

message RefundResponse {
  string refund_id = 1;
  PaymentStatus status = 2;
  int64 refunded_amount = 3;
}

message Payment {
  string id = 1;
  int64 amount = 2;
  string currency = 3;
  string customer_id = 4;
  PaymentStatus status = 5;
  string description = 6;
  string created_at = 7;
  string updated_at = 8;
  map<string, string> metadata = 9;
}

enum PaymentStatus {
  PAYMENT_STATUS_UNSPECIFIED = 0;
  PENDING = 1;
  PROCESSING = 2;
  COMPLETED = 3;
  FAILED = 4;
  REFUNDED = 5;
  CANCELLED = 6;
}
PROTO

# ─── User Service ───
cat > "$PROTO_DIR/user.proto" << 'PROTO'
syntax = "proto3";

package user.v1;

service UserService {
  rpc GetUser(GetUserRequest) returns (User);
  rpc CreateUser(CreateUserRequest) returns (User);
  rpc UpdateUser(UpdateUserRequest) returns (User);
  rpc DeleteUser(DeleteUserRequest) returns (DeleteUserResponse);
  rpc ListUsers(ListUsersRequest) returns (ListUsersResponse);
}

message GetUserRequest {
  string user_id = 1;
}

message CreateUserRequest {
  string name = 1;
  string email = 2;
  string role = 3;
}

message UpdateUserRequest {
  string user_id = 1;
  string name = 2;
  string email = 3;
}

message DeleteUserRequest {
  string user_id = 1;
}

message DeleteUserResponse {
  bool success = 1;
}

message ListUsersRequest {
  int32 page_size = 1;
  string page_token = 2;
}

message ListUsersResponse {
  repeated User users = 1;
  string next_page_token = 2;
}

message User {
  string id = 1;
  string name = 2;
  string email = 3;
  string role = 4;
  string created_at = 5;
}
PROTO

# ─── Create a sample gRPC request file ───
mkdir -p "$COLL_DIR/requests/grpc"

cat > "$COLL_DIR/requests/grpc/create-payment.grpc.jsonc" << 'JSONC'
{
  "format_version": 1,
  "id": "grpc_demo_pay01",
  "name": "Create Payment",
  "description": "Create a new payment via gRPC",
  "service": "payment.v1.PaymentService",
  "method": "CreatePayment",
  "proto_file": "schemas/proto/payment.proto",
  "target": "{{grpc_host}}:{{grpc_port}}",
  "type": "unary",
  "payload": {
    "amount": 2500,
    "currency": "USD",
    "customer_id": "cus_123",
    "description": "Test payment"
  },
  "metadata": {
    "authorization": "Bearer {{api_key}}"
  },
  "deadline_ms": 10000,
  "tls": {
    "enabled": false,
    "skip_verify": false
  },
  "tags": ["payments", "grpc"]
}
JSONC

cat > "$COLL_DIR/requests/grpc/get-user.grpc.jsonc" << 'JSONC'
{
  "format_version": 1,
  "id": "grpc_demo_usr01",
  "name": "Get User",
  "description": "Look up a user by ID",
  "service": "user.v1.UserService",
  "method": "GetUser",
  "proto_file": "schemas/proto/user.proto",
  "target": "{{grpc_host}}:{{grpc_port}}",
  "type": "unary",
  "payload": {
    "user_id": "usr_abc123"
  },
  "metadata": {},
  "deadline_ms": 5000,
  "tls": {
    "enabled": false,
    "skip_verify": false
  },
  "tags": ["users", "grpc"]
}
JSONC

echo ""
echo "✅ Proto files created:"
echo "   $PROTO_DIR/payment.proto (PaymentService: 5 RPCs)"
echo "   $PROTO_DIR/user.proto (UserService: 5 RPCs)"
echo ""
echo "✅ Sample gRPC requests created:"
echo "   requests/grpc/create-payment.grpc.jsonc"
echo "   requests/grpc/get-user.grpc.jsonc"
echo ""
echo "Now open the collection in the app and:"
echo "  1. Click a gRPC request in the sidebar"
echo "  2. The proto file auto-loads → services and methods populate"
echo "  3. Change the method dropdown → payload skeleton fills in"
echo "  4. Or create a new gRPC request (+ → gRPC)"
echo "     and select a proto file to explore available services"
