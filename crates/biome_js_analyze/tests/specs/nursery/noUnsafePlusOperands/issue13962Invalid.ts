/* should generate diagnostics */

interface Order {
	id: number;
}

class Customer {
	name = "";
}

function describeOrder(order: Order): string {
	return "Order: " + order;
}

function describeCustomer(customer: Customer): string {
	return "Customer: " + customer;
}

function describeOrders(orders: Order[]): string {
	return "Orders: " + orders;
}

function describeCallback(callback: () => void): string {
	return "Callback: " + callback;
}

function describeOrderInChain(order: Order): string {
	return "Order: " + order + "!";
}

function describeOrderAfterNumber(order: Order, count: number): string {
	return count + 1 + order + "!";
}

function describeParenthesizedOrder(order: Order): string {
	return "Order: " + (order);
}

function describeNestedOrder(order: Order, prefix: string): string {
	return prefix + ("Order: " + order);
}

function appendOrders(orders: Order[]): string {
	let text = "Orders: ";
	text += orders;
	return text;
}
